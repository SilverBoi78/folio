//! IPC commands. The UI reaches these only through `ui/src/lib/backend/TauriBackend.ts`.

use serde::{Serialize, Serializer};
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request, Response};
use tauri::{AppHandle, Manager, Runtime, State};

use crate::AppState;

/// Header carrying the document id for binary `apply_update` calls.
const DOC_ID_HEADER: &str = "folio-doc-id";
/// Header naming the subscriber that produced an update, so it isn't echoed back.
const SUBSCRIBER_HEADER: &str = "folio-subscriber";

#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    #[error(transparent)]
    Core(#[from] folio_core::Error),
    #[error("{0}")]
    BadRequest(String),
    #[error("the document store is unavailable after an earlier crash; restart Folio")]
    StorePoisoned,
}

// Errors reach the UI as plain strings.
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

/// This device's private workspace. Its id is also the id of its meta doc.
#[tauri::command]
pub async fn local_workspace(state: State<'_, AppState>) -> CommandResult<WorkspaceInfo> {
    let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    Ok(WorkspaceInfo {
        id: hub.store().local_workspace_id()?,
        name: "My Notes".into(),
    })
}

/// Returns the full document state as raw Yjs v1 bytes (an ArrayBuffer in JS).
#[tauri::command]
pub async fn load_doc(doc_id: String, state: State<'_, AppState>) -> CommandResult<Response> {
    let hub = state.hub.lock().map_err(|_| CommandError::StorePoisoned)?;
    Ok(Response::new(hub.store().encode_state(&doc_id)?))
}

/// Subscribes to a document. Returns its full state as raw Yjs v1 bytes; from
/// then on, updates made by other peers arrive as raw bytes on `on_update`.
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

/// Receives a raw Yjs v1 update as the request body; the doc id (and
/// optionally the sending subscriber) travel in headers.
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

/// Permanently deletes a document (a page emptied from the trash).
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

/// Stores an image sent as the raw request body and returns its content id.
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

fn header<'a>(request: &'a Request<'_>, name: &str) -> Option<&'a str> {
    request.headers().get(name).and_then(|v| v.to_str().ok())
}
