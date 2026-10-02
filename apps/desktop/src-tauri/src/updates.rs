use std::sync::Mutex;

use serde::Serialize;
use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, Runtime, State};
use tauri_plugin_updater::{Error as UpdateError, Update, UpdaterExt};

use crate::commands::{CommandError, CommandResult};

#[derive(Default)]
pub struct Updates {
    pending: Mutex<Option<Update>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    current: String,
    notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum UpdateProgress {
    Downloading { done: u64, total: Option<u64> },
    Installing,
}

pub fn configured<R: Runtime>(app: &AppHandle<R>) -> bool {
    let Some(config) = app.config().plugins.0.get("updater") else {
        return false;
    };
    let has_key = config
        .get("pubkey")
        .and_then(Value::as_str)
        .is_some_and(|k| !k.trim().is_empty());
    let has_endpoint = config
        .get("endpoints")
        .and_then(Value::as_array)
        .is_some_and(|e| !e.is_empty());
    has_key && has_endpoint
}

#[tauri::command]
pub fn updates_enabled<R: Runtime>(app: AppHandle<R>) -> bool {
    configured(&app)
}

#[tauri::command]
pub async fn check_for_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, Updates>,
) -> CommandResult<Option<UpdateInfo>> {
    if !configured(&app) {
        return Err(CommandError::Platform(
            "this copy of Folio doesn't update itself. Get new versions from wherever you got this one"
                .into(),
        ));
    }
    let found = app
        .updater()
        .map_err(describe)?
        .check()
        .await
        .map_err(describe)?;
    let info = found.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
    });
    *updates
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = found;
    Ok(info)
}

#[tauri::command]
pub async fn install_update<R: Runtime>(
    app: AppHandle<R>,
    updates: State<'_, Updates>,
    on_progress: Channel<UpdateProgress>,
) -> CommandResult<()> {
    let update = updates
        .pending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
        .ok_or_else(|| CommandError::BadRequest("check for updates first".into()))?;
    let mut done = 0u64;
    let flushing = app.clone();
    update
        .download_and_install(
            |chunk, total| {
                done += chunk as u64;
                let _ = on_progress.send(UpdateProgress::Downloading { done, total });
            },
            || {
                let _ = on_progress.send(UpdateProgress::Installing);
                crate::flush_all(&flushing);
            },
        )
        .await
        .map_err(describe)?;
    app.restart();
}

fn describe(e: UpdateError) -> CommandError {
    let message = match &e {
        UpdateError::Reqwest(_) | UpdateError::Network(_) | UpdateError::ReleaseNotFound => {
            "the update server couldn't be reached. Check your connection and try again".to_owned()
        }
        UpdateError::Minisign(_)
        | UpdateError::SignatureUtf8(_)
        | UpdateError::MissingSignedVersion
        | UpdateError::SignedVersionMismatch { .. } => {
            "the download didn't pass its signature check, so it wasn't installed".to_owned()
        }
        UpdateError::AuthenticationFailed => {
            "the update needs an administrator's password to install".to_owned()
        }
        UpdateError::TempDirNotOnSameMountPoint => {
            "the AppImage can't replace itself from where it is. Move it into your home folder and try again"
                .to_owned()
        }
        UpdateError::Io(io) => folio_core::fsutil::describe_io(io),
        other => format!("the update couldn't be installed ({other})"),
    };
    CommandError::Platform(message)
}
