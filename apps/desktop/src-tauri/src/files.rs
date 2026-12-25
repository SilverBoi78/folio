use std::path::PathBuf;

use folio_core::export::{self, Format};
use folio_core::import;
use tauri::{AppHandle, Runtime, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::commands::{
    CommandError, CommandResult, ExportFormat, ExportResult, ImportResult, blocking,
};
use crate::mirror::{Mirror, MirrorStatus};
use crate::{AppState, MIRROR_FOLDER_KEY, announce_mirror};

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
    Ok(Some(report.into()))
}

#[tauri::command]
pub async fn print_page<R: Runtime>(window: WebviewWindow<R>) -> CommandResult<()> {
    window
        .print()
        .map_err(|e| CommandError::Platform(e.to_string()))
}

fn file_path(path: tauri_plugin_dialog::FilePath) -> CommandResult<PathBuf> {
    path.into_path()
        .map_err(|e| CommandError::Platform(e.to_string()))
}
