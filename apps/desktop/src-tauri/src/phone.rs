use std::path::{Path, PathBuf};

use folio_core::export::{self, Format};
use folio_core::import;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::ipc::Channel;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Runtime, State};

use crate::AppState;
use crate::accounts::TokenStore;
use crate::commands::{
    CommandError, CommandResult, ExportFormat, ExportResult, ImportResult, blocking,
};
use crate::mirror::MirrorStatus;

const PACKAGE: &str = "io.github.silverboi78.folio";
const NO_MIRROR: &str = "the Markdown mirror needs a computer. Use Export instead";
const NO_UPDATER: &str = "this copy of Folio doesn't update itself";

struct Phone<R: Runtime>(PluginHandle<R>);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("phone")
        .setup(|app, api| {
            app.manage(Phone(api.register_android_plugin(PACKAGE, "PhonePlugin")?));
            Ok(())
        })
        .build()
}

async fn ask<R: Runtime, T: DeserializeOwned + Send + 'static>(
    app: &AppHandle<R>,
    command: &'static str,
    args: serde_json::Value,
) -> CommandResult<T> {
    let app = app.clone();
    blocking(move || app.state::<Phone<R>>().0.run_mobile_plugin(command, args))
        .await?
        .map_err(|e| CommandError::Platform(e.to_string()))
}

pub struct Keystore(PluginHandle<tauri::Wry>);

#[derive(Deserialize)]
struct Token {
    token: Option<String>,
}

impl Keystore {
    pub fn new(app: &AppHandle) -> Self {
        Self(app.state::<Phone<tauri::Wry>>().0.clone())
    }

    fn run<T: DeserializeOwned>(
        &self,
        command: &str,
        args: serde_json::Value,
    ) -> Result<T, String> {
        self.0
            .run_mobile_plugin(command, args)
            .map_err(|e| e.to_string())
    }
}

impl TokenStore for Keystore {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        self.run::<Token>("readToken", json!({ "account": account }))
            .map(|found| found.token)
    }

    fn set(&self, account: &str, token: &str) -> Result<(), String> {
        self.run("keepToken", json!({ "account": account, "token": token }))
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.run("forgetToken", json!({ "account": account }))
    }
}

#[derive(Serialize, Deserialize)]
pub struct Edges {
    top: f64,
    right: f64,
    bottom: f64,
    left: f64,
}

#[tauri::command]
pub async fn screen_edges<R: Runtime>(app: AppHandle<R>) -> CommandResult<Edges> {
    ask(&app, "edges", json!({})).await
}

#[tauri::command]
pub async fn set_look<R: Runtime>(
    app: AppHandle<R>,
    dark: bool,
    color: String,
) -> CommandResult<()> {
    ask(&app, "look", json!({ "dark": dark, "color": color })).await
}

#[tauri::command]
pub async fn print_page<R: Runtime>(app: AppHandle<R>) -> CommandResult<()> {
    ask(&app, "print", json!({})).await
}

#[derive(Deserialize)]
struct Saved {
    name: Option<String>,
}

async fn save<R: Runtime>(
    app: &AppHandle<R>,
    name: &str,
    mime: &str,
    bytes: Vec<u8>,
) -> CommandResult<Option<String>> {
    let file = scratch(app, "export")?.join("file");
    std::fs::write(&file, bytes)?;
    let saved: CommandResult<Saved> = ask(
        app,
        "save",
        json!({ "name": name, "mime": mime, "path": file }),
    )
    .await;
    let _ = std::fs::remove_file(&file);
    Ok(saved?.name)
}

fn scratch<R: Runtime>(app: &AppHandle<R>, name: &str) -> CommandResult<PathBuf> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| CommandError::Platform(e.to_string()))?
        .join(name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[tauri::command]
pub async fn export_page<R: Runtime>(
    app: AppHandle<R>,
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
    let (name, mime, bytes, images) = if page.images.is_empty() {
        let mime = match format {
            Format::Markdown => "text/markdown",
            Format::Html => "text/html",
        };
        (page.file_name, mime, page.text.into_bytes(), 0)
    } else {
        let name = Path::new(&page.file_name)
            .with_extension("zip")
            .display()
            .to_string();
        let (zip, images) = export::zip_bundle(
            &[(page.file_name, page.text)],
            &page.images,
            &state.attachments,
        )?;
        (name, "application/zip", zip, images)
    };
    Ok(save(&app, &name, mime, bytes)
        .await?
        .map(|path| ExportResult {
            path,
            pages: 1,
            images,
        }))
}

#[tauri::command]
pub async fn export_workspace<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> CommandResult<Option<ExportResult>> {
    let ws = state.workspaces.get(&workspace_id)?;
    let name = ws.name();
    let bundle = export::workspace(
        ws.hub()?.store(),
        &state.attachments,
        &ws.id,
        &name,
        format.into(),
    )?;
    let pages = bundle
        .files
        .iter()
        .filter(|(path, _)| path != "index.html")
        .count();
    let (zip, images) = export::zip_bundle(&bundle.files, &bundle.images, &state.attachments)?;
    let file = format!("{}.zip", folio_core::layout::sanitize(&name));
    Ok(save(&app, &file, "application/zip", zip)
        .await?
        .map(|path| ExportResult {
            path,
            pages,
            images,
        }))
}

#[tauri::command]
pub async fn import_folder<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Option<ImportResult>> {
    let ws = state.workspaces.get(&workspace_id)?;
    ws.check_writable()?;
    let folder = scratch(&app, "import")?;
    let picked: Saved = ask(&app, "pickFolder", json!({ "into": folder })).await?;
    let Some(name) = picked.name else {
        return Ok(None);
    };
    let attachments = state.attachments.clone();
    let from = folder.clone();
    let report =
        blocking(move || import::import_folder(&ws.hub, &attachments, &ws.id, &from, Some(&name)))
            .await?;
    let _ = std::fs::remove_dir_all(&folder);
    Ok(Some(report?.into()))
}

#[tauri::command]
pub async fn choose_mirror_folder() -> CommandResult<Option<MirrorStatus>> {
    Err(CommandError::BadRequest(NO_MIRROR.into()))
}

#[tauri::command]
pub async fn stop_mirror() -> CommandResult<()> {
    Err(CommandError::BadRequest(NO_MIRROR.into()))
}

#[tauri::command]
pub async fn open_mirror_folder() -> CommandResult<()> {
    Err(CommandError::BadRequest(NO_MIRROR.into()))
}

#[tauri::command]
pub fn updates_enabled() -> bool {
    false
}

#[tauri::command]
pub async fn check_for_update() -> CommandResult<Option<()>> {
    Err(CommandError::BadRequest(NO_UPDATER.into()))
}

#[tauri::command]
pub async fn install_update(on_progress: Channel<()>) -> CommandResult<()> {
    drop(on_progress);
    Err(CommandError::BadRequest(NO_UPDATER.into()))
}
