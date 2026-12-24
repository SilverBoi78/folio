use std::path::PathBuf;

use serde::{Deserialize, Serialize, Serializer};
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request, Response};
use tauri::{AppHandle, Manager, Runtime, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use folio_core::export::{self, Format};
use folio_core::hub::WORK_BUDGET;
use folio_core::{Backlink, DbRow, Query, SearchHit, TagCount, TaskEntry, import, transfer};

use crate::mirror::{Mirror, MirrorError, MirrorStatus};
use crate::workspaces::{WorkspaceInfo, WorkspaceState};
use crate::{AppState, BUSY_TICK, MIRROR_FOLDER_KEY, announce_mirror, report_index_run};

const DEFAULT_SEARCH_LIMIT: usize = 30;
const MAX_SEARCH_LIMIT: usize = 200;

const DOC_ID_HEADER: &str = "folio-doc-id";
const WORKSPACE_HEADER: &str = "folio-workspace-id";
const SUBSCRIBER_HEADER: &str = "folio-subscriber";

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Core(#[from] folio_core::Error),
    #[error("{0}")]
    BadRequest(String),
    #[error("something went wrong inside Folio. Restart it; everything already saved is safe")]
    StorePoisoned,
    #[error(transparent)]
    Mirror(#[from] MirrorError),
    #[error("{}", folio_core::fsutil::describe_io(.0))]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Platform(String),
    #[error("You can only view this workspace.")]
    ReadOnly,
    #[error("that workspace isn't on this device anymore")]
    UnknownWorkspace(String),
    #[error(transparent)]
    Sync(#[from] folio_sync::Error),
}

impl Serialize for CommandError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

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

#[tauri::command]
pub fn startup_problem<R: Runtime>(app: AppHandle<R>) -> Option<String> {
    app.try_state::<crate::StartupProblem>()
        .map(|p| p.0.clone())
}

#[tauri::command]
pub fn startup_notices(state: State<'_, AppState>) -> Vec<String> {
    std::mem::take(
        &mut *state
            .notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

#[tauri::command]
pub async fn workspace(
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<WorkspaceInfo> {
    crate::accounts::workspace_infos(&state)
        .into_iter()
        .find(|w| w.id == workspace_id)
        .ok_or(CommandError::UnknownWorkspace(workspace_id))
}

#[tauri::command]
pub async fn local_workspace_id(state: State<'_, AppState>) -> CommandResult<String> {
    Ok(state.local_id.clone())
}

#[tauri::command]
pub async fn load_doc(
    workspace_id: String,
    doc_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Response> {
    let ws = state.workspaces.get(&workspace_id)?;
    let hub = ws.hub()?;
    Ok(Response::new(hub.store().encode_state(&doc_id)?))
}

#[tauri::command]
pub async fn open_doc(
    workspace_id: String,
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
    let ws = state.workspaces.get(&workspace_id)?;
    let mut hub = ws.hub()?;
    let listener = Box::new(move |update: &[u8]| {
        on_update
            .send(InvokeResponseBody::Raw(update.to_vec()))
            .is_ok()
    });
    Ok(Response::new(hub.open(&doc_id, &subscriber, listener)?))
}

#[tauri::command]
pub async fn close_doc(
    workspace_id: String,
    doc_id: String,
    subscriber: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let Some(ws) = state.workspaces.find(&workspace_id) else {
        return Ok(());
    };
    ws.hub()?.close(&doc_id, &subscriber);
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
    let ws = request_workspace(&request, &state)?;
    ws.check_writable()?;
    ws.hub()?.apply_update(doc_id, update, origin)?;
    Ok(())
}

#[tauri::command]
pub async fn delete_doc(
    workspace_id: String,
    doc_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let ws = state.workspaces.get(&workspace_id)?;
    ws.check_writable()?;
    ws.hub()?.delete(&doc_id)?;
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
    request_workspace(&request, &state)?.check_writable()?;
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
    workspace_id: String,
    query: String,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<SearchHit>> {
    let limit = limit.unwrap_or(DEFAULT_SEARCH_LIMIT).min(MAX_SEARCH_LIMIT);
    with_fresh_index(&app, &state, &workspace_id, |hub| {
        Ok(hub.store().search(&query, limit)?)
    })
}

#[tauri::command]
pub async fn backlinks<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    page_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<Backlink>> {
    with_fresh_index(&app, &state, &workspace_id, |hub| {
        Ok(hub.store().backlinks(&page_id)?)
    })
}

#[tauri::command]
pub async fn tags<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<TagCount>> {
    with_fresh_index(&app, &state, &workspace_id, |hub| Ok(hub.store().tags()?))
}

#[tauri::command]
pub async fn pages_with_tag<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    tag: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<String>> {
    with_fresh_index(&app, &state, &workspace_id, |hub| {
        Ok(hub.store().pages_with_tag(&tag)?)
    })
}

#[tauri::command]
pub async fn tasks<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<TaskEntry>> {
    with_fresh_index(&app, &state, &workspace_id, |hub| {
        Ok(hub.store().tasks()?)
    })
}

#[tauri::command]
pub async fn database_rows<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    database_id: String,
    query: Query,
    state: State<'_, AppState>,
) -> CommandResult<Vec<DbRow>> {
    with_fresh_index(&app, &state, &workspace_id, |hub| {
        Ok(hub.store().database_rows(&database_id, &query)?)
    })
}

#[tauri::command]
pub async fn page_edited_at(
    workspace_id: String,
    page_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Option<i64>> {
    let ws = state.workspaces.get(&workspace_id)?;
    Ok(ws.hub()?.store().edited_at(&page_id)?)
}

#[tauri::command]
pub async fn rebuild_index<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let ws = state.workspaces.get(&workspace_id)?;
    blocking(move || {
        ws.hub()?.reset_index()?;
        loop {
            let run = ws.hub()?.index_recent(WORK_BUDGET);
            report_index_run(&app, &ws, &run);
            if run.remaining == 0 {
                return Ok(());
            }
            std::thread::sleep(BUSY_TICK);
        }
    })
    .await?
}

#[tauri::command]
pub async fn mirror_status(
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<MirrorStatus> {
    let ws = state.workspaces.get(&workspace_id)?;
    let mirror = ws.mirror.lock().map_err(|_| CommandError::StorePoisoned)?;
    Ok(mirror
        .as_ref()
        .map(|m| m.status().clone())
        .unwrap_or_default())
}

#[tauri::command]
pub async fn choose_mirror_folder<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Option<MirrorStatus>> {
    let ws = state.workspaces.get(&workspace_id)?;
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
    if let Some(other) = state.workspaces.all().into_iter().find(|other| {
        other.id != ws.id
            && other
                .mirror
                .lock()
                .ok()
                .and_then(|m| m.as_ref().map(|m| m.root() == folder))
                .unwrap_or(false)
    }) {
        return Err(CommandError::BadRequest(format!(
            "{} already mirrors into that folder. Choose another one.",
            other.name()
        )));
    }
    let mirror = Mirror::open(&folder)?;
    ws.hub()?
        .store()
        .set_setting(MIRROR_FOLDER_KEY, &folder.display().to_string())?;
    let status = mirror.status().clone();
    *ws.mirror.lock().map_err(|_| CommandError::StorePoisoned)? = Some(mirror);
    announce_mirror(&app, &ws.id, &status);
    Ok(Some(status))
}

#[tauri::command]
pub async fn stop_mirror<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let ws = state.workspaces.get(&workspace_id)?;
    ws.hub()?.store().set_setting(MIRROR_FOLDER_KEY, "")?;
    *ws.mirror.lock().map_err(|_| CommandError::StorePoisoned)? = None;
    announce_mirror(&app, &ws.id, &MirrorStatus::default());
    Ok(())
}

#[tauri::command]
pub async fn open_mirror_folder<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let ws = state.workspaces.get(&workspace_id)?;
    let folder = {
        let mirror = ws.mirror.lock().map_err(|_| CommandError::StorePoisoned)?;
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
    workspace_id: String,
    page_id: String,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> CommandResult<Option<ExportResult>> {
    let format = Format::from(format);
    let ws = state.workspaces.get(&workspace_id)?;
    let page = export::single_page(
        ws.hub()?.store(),
        &state.attachments,
        &ws.id,
        &page_id,
        format,
    )?;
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
    workspace_id: String,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> CommandResult<Option<ExportResult>> {
    let format = Format::from(format);
    let ws = state.workspaces.get(&workspace_id)?;
    let dialog = app
        .dialog()
        .file()
        .set_title("Choose where to put the export")
        .set_parent(&window);
    let Some(parent) = blocking(move || dialog.blocking_pick_folder()).await? else {
        return Ok(None);
    };
    let parent = file_path(parent)?;
    let name = ws.name();
    let bundle = export::workspace(ws.hub()?.store(), &state.attachments, &ws.id, &name, format)?;
    let dest = export::unique_dir(&parent, &name);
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
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Option<ImportResult>> {
    let ws = state.workspaces.get(&workspace_id)?;
    ws.check_writable()?;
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
    let attachments = state.attachments.clone();
    let report = blocking(move || {
        import::import_folder(&ws.hub, &attachments, &ws.id, &folder, Some(&name))
    })
    .await??;
    Ok(Some(ImportResult {
        pages: report.pages,
        images: report.images,
        root_id: report.root,
        skipped: report.skipped,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRequest {
    pages: Option<Vec<String>>,
    with_inner: bool,
}

impl TransferRequest {
    fn select(&self) -> transfer::Request<'_> {
        transfer::Request {
            pages: self.pages.as_deref(),
            with_inner: self.with_inner,
            ..transfer::Request::default()
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferCheck {
    pages: usize,
    links_left: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    pages: usize,
    links_left: usize,
    images_missing: usize,
    root_ids: Vec<String>,
}

#[tauri::command]
pub async fn check_transfer(
    workspace_id: String,
    request: TransferRequest,
    state: State<'_, AppState>,
) -> CommandResult<TransferCheck> {
    let ws = state.workspaces.get(&workspace_id)?;
    let check = blocking(move || transfer::check(place(&ws), &request.select())).await??;
    Ok(TransferCheck {
        pages: check.pages,
        links_left: check.links_left,
    })
}

#[tauri::command]
pub async fn transfer_pages(
    workspace_id: String,
    request: TransferRequest,
    target_id: String,
    parent: Option<String>,
    wrap_in: Option<String>,
    remove: bool,
    state: State<'_, AppState>,
) -> CommandResult<TransferResult> {
    let from = state.workspaces.get(&workspace_id)?;
    let to = state.workspaces.get(&target_id)?;
    to.check_writable()?;
    if remove {
        from.check_writable()?;
        if from.id == to.id {
            return Err(CommandError::BadRequest(
                "those pages are already in this workspace".into(),
            ));
        }
    }
    let attachments = state.attachments.clone();
    blocking(move || {
        let request = transfer::Request {
            parent: parent.as_deref(),
            wrap_in: wrap_in.as_deref(),
            ..request.select()
        };
        let copied = transfer::copy(place(&from), place(&to), &request)?;
        if remove {
            transfer::trash_originals(place(&from), &copied)?;
        }
        Ok(TransferResult {
            pages: copied.pages,
            links_left: copied.links_left,
            images_missing: copied
                .images
                .iter()
                .filter(|id| !matches!(attachments.mime(id), Ok(Some(_))))
                .count(),
            root_ids: copied.roots,
        })
    })
    .await?
}

fn place(ws: &WorkspaceState) -> transfer::Place<'_> {
    transfer::Place {
        hub: &ws.hub,
        workspace: &ws.id,
    }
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
    workspace_id: &str,
    query: impl FnOnce(&folio_core::DocHub) -> CommandResult<T>,
) -> CommandResult<T> {
    let ws = state.workspaces.get(workspace_id)?;
    let (run, result) = {
        let mut hub = ws.hub()?;
        let run = hub.index_recent(WORK_BUDGET);
        (run, query(&hub))
    };
    report_index_run(app, &ws, &run);
    result
}

fn request_workspace(
    request: &Request<'_>,
    state: &AppState,
) -> CommandResult<std::sync::Arc<WorkspaceState>> {
    let id = header(request, WORKSPACE_HEADER)
        .ok_or_else(|| CommandError::BadRequest(format!("missing {WORKSPACE_HEADER} header")))?;
    state.workspaces.get(id)
}

pub(crate) fn header<'a>(request: &'a Request<'_>, name: &str) -> Option<&'a str> {
    request.headers().get(name).and_then(|v| v.to_str().ok())
}
