use folio_protocol::api::{CreatedInvite, CreatedLink, Device, Person};
use tauri::{AppHandle, Runtime, State};

use crate::AppState;
use crate::accounts::{client_for, forget_account};
use crate::commands::{CommandError, CommandResult};

fn supported<T>(result: folio_sync::Result<T>) -> CommandResult<T> {
    result.map_err(|e| match e.code() {
        Some("not-found" | "unexpected") => CommandError::BadRequest(
            "This server runs an older version of Folio that can't do this yet. Ask whoever runs it to update it.".into(),
        ),
        _ => e.into(),
    })
}

#[tauri::command]
pub async fn devices(account_id: String, state: State<'_, AppState>) -> CommandResult<Vec<Device>> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.devices().await)
}

#[tauri::command]
pub async fn sign_out_device(
    account_id: String,
    device_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.sign_out_device(&device_id).await)
}

#[tauri::command]
pub async fn create_device_link(
    account_id: String,
    state: State<'_, AppState>,
) -> CommandResult<CreatedLink> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.create_device_link().await)
}

#[tauri::command]
pub async fn change_password(
    account_id: String,
    current: String,
    password: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.change_password(&current, &password).await)
}

#[tauri::command]
pub async fn delete_account<R: Runtime>(
    app: AppHandle<R>,
    account_id: String,
    password: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.delete_account(&password).await)?;
    forget_account(&app, &state, &account_id).await?;
    Ok(())
}

#[tauri::command]
pub async fn people(account_id: String, state: State<'_, AppState>) -> CommandResult<Vec<Person>> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.people().await)
}

#[tauri::command]
pub async fn invite_person(
    account_id: String,
    state: State<'_, AppState>,
) -> CommandResult<CreatedInvite> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.invite_person().await)
}

#[tauri::command]
pub async fn create_reset_link(
    account_id: String,
    user_id: String,
    state: State<'_, AppState>,
) -> CommandResult<CreatedLink> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.create_reset_link(&user_id).await)
}

#[tauri::command]
pub async fn set_admin(
    account_id: String,
    user_id: String,
    admin: bool,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.set_admin(&user_id, admin).await)
}

#[tauri::command]
pub async fn remove_person(
    account_id: String,
    user_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (client, _) = client_for(&state, &account_id)?;
    supported(client.remove_person(&user_id).await)
}
