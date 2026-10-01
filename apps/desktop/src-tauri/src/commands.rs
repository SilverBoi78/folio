use std::path::PathBuf;

use serde::{Deserialize, Serialize, Serializer};
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request, Response};
use tauri::{AppHandle, Manager, Runtime, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use folio_core::export::{self, Format};
use folio_core::{Backlink, DbRow, Query, SearchHit, TagCount, TaskEntry, import};

use crate::mirror::{Mirror, MirrorError, MirrorStatus};
use crate::{AppState, MIRROR_FOLDER_KEY, announce_mirror, report_index_run};

const WORKSPACE_NAME: &str = "My Notes";

const DEFAULT_SEARCH_LIMIT: usize = 30;
const MAX_SEARCH_LIMIT: usize = 200;

const DOC_ID_HEADER: &str = "folio-doc-id";
const SUBSCRIBER_HEADER: &str = "folio-subscriber";

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Core(#[from] folio_core::Error),
    #[error("{0}")]
    BadRequest(String),
    #[error("the document store is unavailable after an earlier crash; restart Folio")]
    StorePoisoned,
    #[error(transparent)]
    Mirror(#[from] MirrorError),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Platform(String),
}

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

type CommandResult<T> = Result<T, CommandError>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    protocol_version: u32,
    data_dir: Option<String>,
}

#[tauri::command]
pub fn app_info<R: Runtime>(app: AppHandle<R>) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        protocol_version: folio_protocol::PROTOCOL_VERSION,
        data_dir: app
            .path()
            .app_data_dir()
            .ok()
            .map(|p| p.display().to_string()),
    }
}

#[derive(Serialize)]
pub struct WorkspaceInfo {
    id: String,
    name: String,
}

#[tauri::command]
pub async fn local_workspace(state: State<'_, AppState>) -> CommandResult<WorkspaceInfo> {
    let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    Ok(WorkspaceInfo {
        id: hub.store().local_workspace_id()?,
        name: WORKSPACE_NAME.into(),
    })
}

#[tauri::command]
pub async fn load_doc(doc_id: String, state: State<'_, AppState>) -> CommandResult<Response> {
    let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    Ok(Response::new(hub.store().encode_state(&doc_id)?))
}

#[tauri::command]
pub async fn open_doc(
    doc_id: String,
    subscriber: String,
    on_update: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CommandResult<Response> {
    if subscriber.trim().is_empty() {
        return Err(CommandError::BadRequest(
            "subscriber must not be empty".into(),
        ));
    }
    let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    let listener = Box::new(move |update: &[u8]| {
        on_update
            .send(InvokeResponseBody::Raw(update.to_vec()))
            .is_ok()
    });
    Ok(Response::new(hub.open(&doc_id, &subscriber, listener)?))
}

#[tauri::command]
pub async fn close_doc(
    doc_id: String,
    subscriber: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    hub.close(&doc_id, &subscriber);
    Ok(())
}

#[tauri::command]
pub async fn apply_update(request: Request<'_>, state: State<'_, AppState>) -> CommandResult<()> {
    let InvokeBody::Raw(update) = request.body() else {
        return Err(CommandError::BadRequest(
            "apply_update expects the update as raw bytes".into(),
        ));
    };
    let doc_id = header(&request, DOC_ID_HEADER)
        .ok_or_else(|| CommandError::BadRequest(format!("missing {DOC_ID_HEADER} header")))?;
    let origin = header(&request, SUBSCRIBER_HEADER);

    let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    hub.apply_update(doc_id, update, origin)?;
    Ok(())
}

#[tauri::command]
pub async fn delete_doc(doc_id: String, state: State<'_, AppState>) -> CommandResult<()> {
    let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    hub.delete(&doc_id)?;
    Ok(())
}

#[derive(Serialize)]
pub struct AttachmentInfo {
    id: String,
    mime: &'static str,
    size: usize,
}

#[tauri::command]
pub async fn put_attachment(
    request: Request<'_>,
    state: State<'_, AppState>,
) -> CommandResult<AttachmentInfo> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(CommandError::BadRequest(
            "put_attachment expects the file as raw bytes".into(),
        ));
    };
    let a = state.attachments.put(bytes)?;
    Ok(AttachmentInfo {
        id: a.id,
        mime: a.mime,
        size: a.size,
    })
}

#[tauri::command]
pub async fn search<R: Runtime>(
    app: AppHandle<R>,
    query: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<SearchHit>> {
    let limit = limit.unwrap_or(DEFAULT_SEARCH_LIMIT).min(MAX_SEARCH_LIMIT);
    with_fresh_index(&app, &state, |hub| Ok(hub.store().search(&query, limit)?))
}

#[tauri::command]
pub async fn backlinks<R: Runtime>(
    app: AppHandle<R>,
    page_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<Backlink>> {
    with_fresh_index(&app, &state, |hub| Ok(hub.store().backlinks(&page_id)?))
}

#[tauri::command]
pub async fn tags<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<TagCount>> {
    with_fresh_index(&app, &state, |hub| Ok(hub.store().tags()?))
}

#[tauri::command]
pub async fn pages_with_tag<R: Runtime>(
    app: AppHandle<R>,
    tag: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<String>> {
    with_fresh_index(&app, &state, |hub| Ok(hub.store().pages_with_tag(&tag)?))
}

#[tauri::command]
pub async fn tasks<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<TaskEntry>> {
    with_fresh_index(&app, &state, |hub| Ok(hub.store().tasks()?))
}

#[tauri::command]
pub async fn database_rows<R: Runtime>(
    app: AppHandle<R>,
    database_id: String,
    query: Query,
    state: State<'_, AppState>,
) -> CommandResult<Vec<DbRow>> {
    with_fresh_index(&app, &state, |hub| {
        Ok(hub.store().database_rows(&database_id, &query)?)
    })
}

#[tauri::command]
pub async fn page_edited_at(
    page_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Option<i64>> {
    let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    Ok(hub.store().edited_at(&page_id)?)
}

#[tauri::command]
pub async fn rebuild_index<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let run = {
        let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        hub.rebuild_index()?
    };
    report_index_run(&app, &run);
    Ok(())
}

#[tauri::command]
pub async fn mirror_status(state: State<'_, AppState>) -> CommandResult<MirrorStatus> {
    let mirror = state
        .mirror
        .lock()
        .map_err(|_| CommandError::StorePoisoned)?;
    Ok(mirror
        .as_ref()
        .map(|m| m.status().clone())
        .unwrap_or_default())
}

#[tauri::command]
pub async fn choose_mirror_folder<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
) -> CommandResult<Option<MirrorStatus>> {
    let picker = app
        .dialog()
        .file()
        .set_title("Choose an empty folder for the Markdown mirror")
        .set_parent(&window);
    let Some(folder) = blocking(move || picker.blocking_pick_folder()).await? else {
        return Ok(None);
    };
    let folder = file_path(folder)?;
    Mirror::check_folder(&folder)?;
    let mirror = Mirror::open(&folder)?;
    {
        let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        hub.store()
            .set_setting(MIRROR_FOLDER_KEY, &folder.display().to_string())?;
    }
    let status = mirror.status().clone();
    *state
        .mirror
        .lock()
        .map_err(|_| CommandError::StorePoisoned)? = Some(mirror);
    announce_mirror(&app, &status);
    Ok(Some(status))
}

#[tauri::command]
pub async fn stop_mirror<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    {
        let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        hub.store().set_setting(MIRROR_FOLDER_KEY, "")?;
    }
    *state
        .mirror
        .lock()
        .map_err(|_| CommandError::StorePoisoned)? = None;
    announce_mirror(&app, &MirrorStatus::default());
    Ok(())
}

#[tauri::command]
pub async fn open_mirror_folder<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let folder = {
        let mirror = state
            .mirror
            .lock()
            .map_err(|_| CommandError::StorePoisoned)?;
        mirror.as_ref().map(|m| m.root().to_path_buf())
    };
    let Some(folder) = folder else {
        return Err(CommandError::BadRequest(
            "the Markdown mirror is off".into(),
        ));
    };
    app.opener()
        .open_path(folder.display().to_string(), None::<&str>)
        .map_err(|e| CommandError::Platform(e.to_string()))
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Markdown,
    Html,
}

impl From<ExportFormat> for Format {
    fn from(f: ExportFormat) -> Self {
        match f {
            ExportFormat::Markdown => Format::Markdown,
            ExportFormat::Html => Format::Html,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    path: String,
    pages: usize,
    images: usize,
}

#[tauri::command]
pub async fn export_page<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    page_id: String,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> CommandResult<Option<ExportResult>> {
    let format = Format::from(format);
    let page = {
        let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        export::single_page(
            hub.store(),
            &state.attachments,
            &state.workspace_id,
            &page_id,
            format,
        )?
    };
    let (label, ext) = match format {
        Format::Markdown => ("Markdown", "md"),
        Format::Html => ("Web page", "html"),
    };
    let dialog = app
        .dialog()
        .file()
        .set_title("Export page")
        .set_file_name(&page.file_name)
        .add_filter(label, &[ext])
        .set_parent(&window);
    let Some(file) = blocking(move || dialog.blocking_save_file()).await? else {
        return Ok(None);
    };
    let file = file_path(file)?;
    let summary = export::write_single(&page, &state.attachments, &file)?;
    Ok(Some(ExportResult {
        path: file.display().to_string(),
        pages: summary.pages,
        images: summary.images,
    }))
}

#[tauri::command]
pub async fn export_workspace<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> CommandResult<Option<ExportResult>> {
    let format = Format::from(format);
    let dialog = app
        .dialog()
        .file()
        .set_title("Choose where to put the export")
        .set_parent(&window);
    let Some(parent) = blocking(move || dialog.blocking_pick_folder()).await? else {
        return Ok(None);
    };
    let parent = file_path(parent)?;
    let bundle = {
        let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        export::workspace(
            hub.store(),
            &state.attachments,
            &state.workspace_id,
            WORKSPACE_NAME,
            format,
        )?
    };
    let dest = export::unique_dir(&parent, WORKSPACE_NAME);
    let summary = export::write_bundle(&bundle, &state.attachments, &dest)?;
    Ok(Some(ExportResult {
        path: dest.display().to_string(),
        pages: summary.pages,
        images: summary.images,
    }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pages: usize,
    images: usize,
    root_id: Option<String>,
    skipped: Vec<String>,
}

#[tauri::command]
pub async fn import_folder<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    state: State<'_, AppState>,
) -> CommandResult<Option<ImportResult>> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Choose a folder of Markdown notes")
        .set_parent(&window);
    let Some(folder) = blocking(move || dialog.blocking_pick_folder()).await? else {
        return Ok(None);
    };
    let folder = file_path(folder)?;
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Imported notes".into());
    let report = {
        let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        import::import_folder(
            &mut hub,
            &state.attachments,
            &state.workspace_id,
            &folder,
            Some(&name),
        )?
    };
    Ok(Some(ImportResult {
        pages: report.pages,
        images: report.images,
        root_id: report.root,
        skipped: report.skipped,
    }))
}

#[tauri::command]
pub async fn print_page<R: Runtime>(window: WebviewWindow<R>) -> CommandResult<()> {
    window
        .print()
        .map_err(|e| CommandError::Platform(e.to_string()))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> CommandResult<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| CommandError::Platform(e.to_string()))
}

fn file_path(path: tauri_plugin_dialog::FilePath) -> CommandResult<PathBuf> {
    path.into_path()
        .map_err(|e| CommandError::Platform(e.to_string()))
}

fn with_fresh_index<R: Runtime, T>(
    app: &AppHandle<R>,
    state: &AppState,
    query: impl FnOnce(&folio_core::DocHub) -> CommandResult<T>,
) -> CommandResult<T> {
    let (run, result) = {
        let mut hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
        let run = hub.index_pending();
        (run, query(&hub))
    };
    report_index_run(app, &run);
    result
}

fn header<'a>(request: &'a Request<'_>, name: &str) -> Option<&'a str> {
    request.headers().get(name).and_then(|v| v.to_str().ok())
}
