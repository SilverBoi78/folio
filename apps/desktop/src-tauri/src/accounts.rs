use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use folio_core::AttachmentStore;
use folio_protocol::api::{
    AcceptInvite, CreatedInvite, LinkKind, Me, Member, Role, ServerInfo, SessionResponse,
    SignupRequest, User, WorkspaceRef,
};
use folio_sync::{Client, Engine, Event, Host, State as SyncState, Status, Target};
use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody, Request};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

use crate::AppState;
use crate::commands::{CommandError, CommandResult, header, raw_body};
use crate::workspaces::{
    AccountRecord, Kind, SharedMeta, WorkspaceInfo, WorkspaceState, open_store,
};

#[cfg(not(target_os = "android"))]
pub const KEYCHAIN_SERVICE: &str = "net.folio-notes.desktop";
pub const ACCOUNTS_EVENT: &str = "accounts-changed";
pub const WORKSPACES_EVENT: &str = "workspaces-changed";
pub const SYNC_STATUS_EVENT: &str = "sync-status";
pub const SYNC_PROBLEM_EVENT: &str = "sync-problem";
pub const ATTACHMENT_READY_EVENT: &str = "attachment-ready";
const WORKSPACE_HEADER: &str = "folio-workspace-id";
const DOC_HEADER: &str = "folio-doc-id";

pub trait TokenStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>, String>;
    fn set(&self, account: &str, token: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

#[cfg(not(target_os = "android"))]
pub struct Keychain;

#[cfg(not(target_os = "android"))]
impl TokenStore for Keychain {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(token) => Ok(Some(token)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, account: &str, token: &str) -> Result<(), String> {
        keyring::Entry::new(KEYCHAIN_SERVICE, account)
            .and_then(|entry| entry.set_password(token))
            .map_err(|e| e.to_string())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        let entry = keyring::Entry::new(KEYCHAIN_SERVICE, account).map_err(|e| e.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
#[derive(Default)]
pub struct MemoryTokens(std::sync::Mutex<HashMap<String, String>>);

#[cfg(test)]
impl TokenStore for MemoryTokens {
    fn get(&self, account: &str) -> Result<Option<String>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|e| e.to_string())?
            .get(account)
            .cloned())
    }

    fn set(&self, account: &str, token: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|e| e.to_string())?
            .insert(account.to_owned(), token.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        self.0.lock().map_err(|e| e.to_string())?.remove(account);
        Ok(())
    }
}

pub struct Live {
    pub client: Option<Client>,
    pub engine: Option<Engine>,
    pub status: Status,
    pub remembered: bool,
}

impl Live {
    fn starting() -> Self {
        Self {
            status: Status {
                state: SyncState::Connecting,
                message: None,
                retry_in_ms: None,
            },
            ..Self::signed_out()
        }
    }

    fn signed_out() -> Self {
        Self {
            client: None,
            engine: None,
            status: Status {
                state: SyncState::SignedOut,
                message: Some("Sign in again to keep syncing.".into()),
                retry_in_ms: None,
            },
            remembered: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountInfo {
    pub id: String,
    pub server: String,
    pub server_name: String,
    pub user: User,
    pub admin: bool,
    pub status: Status,
    pub remembered: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerCheck {
    pub server: String,
    pub name: String,
    pub open_signup: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InviteDetails {
    pub kind: LinkKind,
    pub user: Option<User>,
    pub server: String,
    pub server_name: String,
    pub workspace: Option<WorkspaceRef>,
    pub role: Option<Role>,
    pub invited_by: Option<String>,
    pub expires_at: i64,
    pub account_id: Option<String>,
    pub already_member: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewAccount {
    pub username: String,
    #[serde(default)]
    pub name: Option<String>,
    pub password: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accepted {
    pub account_id: String,
    pub workspace_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SyncStatusEvent<'a> {
    workspace_id: &'a str,
    status: &'a Status,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ProblemEvent<'a> {
    workspace_id: &'a str,
    message: &'a str,
}

pub struct DesktopHost<R: Runtime> {
    app: AppHandle<R>,
    account: String,
}

impl<R: Runtime> Host for DesktopHost<R> {
    fn workspaces(&self, me: &Me) -> Vec<Target> {
        let state = self.app.state::<AppState>();
        apply_me(&self.app, &state, &self.account, me)
    }

    fn event(&self, event: Event) {
        let state = self.app.state::<AppState>();
        match event {
            Event::Account(status) => {
                if let Ok(mut accounts) = state.accounts.lock()
                    && let Some(live) = accounts.live.get_mut(&self.account)
                {
                    live.status = status;
                }
                emit(&self.app, ACCOUNTS_EVENT, ());
            }
            Event::Workspace { workspace, status } => {
                if let Some(ws) = state.workspaces.find(&workspace) {
                    ws.update_meta(|m| m.status = Some(status.clone()));
                }
                emit(
                    &self.app,
                    SYNC_STATUS_EVENT,
                    SyncStatusEvent {
                        workspace_id: &workspace,
                        status: &status,
                    },
                );
            }
            Event::Presence {
                workspace,
                doc,
                update,
            } => {
                if let Ok(mut presence) = state.presence.lock() {
                    let key = (workspace, doc);
                    if let Some(channel) = presence.get(&key)
                        && channel.send(InvokeResponseBody::Raw(update)).is_err()
                    {
                        presence.remove(&key);
                    }
                }
            }
            Event::AttachmentReady { id } => emit(&self.app, ATTACHMENT_READY_EVENT, id),
            Event::Problem { workspace, message } => emit(
                &self.app,
                SYNC_PROBLEM_EVENT,
                ProblemEvent {
                    workspace_id: &workspace,
                    message: &message,
                },
            ),
            Event::Me(_) => {}
        }
    }

    fn attachments(&self) -> Arc<AttachmentStore> {
        self.app.state::<AppState>().attachments.clone()
    }
}

pub fn apply_me<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    account: &str,
    me: &Me,
) -> Vec<Target> {
    let mut targets = Vec::new();
    let Ok(mut accounts) = state.accounts.lock() else {
        return targets;
    };
    let taken: HashSet<String> = accounts
        .registry
        .accounts
        .iter()
        .filter(|a| a.id != account)
        .flat_map(|a| a.workspaces.iter().map(|w| w.id.clone()))
        .collect();
    let Some(record) = accounts.registry.account_mut(account) else {
        return targets;
    };
    let before: HashSet<String> = record.workspaces.iter().map(|w| w.id.clone()).collect();
    let wanted: Vec<_> = me
        .workspaces
        .iter()
        .filter(|w| !taken.contains(&w.id))
        .cloned()
        .collect();
    let changed = record.user != me.user || record.admin != me.admin || record.workspaces != wanted;
    record.user = me.user.clone();
    record.admin = me.admin;
    record.workspaces = wanted.clone();
    if changed && let Err(e) = accounts.registry.save(&state.data_dir) {
        eprintln!("folio: couldn't save the account list: {e}");
    }
    drop(accounts);

    let now: HashSet<&str> = wanted.iter().map(|w| w.id.as_str()).collect();
    for id in before.iter().filter(|id| !now.contains(id.as_str())) {
        if state
            .workspaces
            .find(id)
            .is_some_and(|ws| ws.meta().account.as_deref() == Some(account))
        {
            state.workspaces.remove(id);
            if let Ok(mut presence) = state.presence.lock() {
                presence.retain(|(ws, _), _| ws != id);
            }
        }
    }
    for summary in wanted {
        let ws = match state.workspaces.find(&summary.id) {
            Some(ws) => {
                ws.update_meta(|m| {
                    m.name = summary.name.clone();
                    m.role = summary.role;
                });
                ws
            }
            None => match open_store(&state.data_dir, account, &summary.id) {
                Ok((store, repair)) => {
                    if let Some(repair) = &repair {
                        state.notice(crate::workspaces::repair_notice(
                            &summary.name,
                            true,
                            repair,
                        ));
                    }
                    state.workspaces.insert(WorkspaceState::open(
                        &summary.id,
                        Kind::Shared,
                        store,
                        SharedMeta {
                            name: summary.name.clone(),
                            role: summary.role,
                            account: Some(account.to_owned()),
                            status: None,
                        },
                    ))
                }
                Err(e) => {
                    eprintln!("folio: couldn't open the copy of {}: {e}", summary.name);
                    continue;
                }
            },
        };
        targets.push(Target {
            workspace: summary.id.clone(),
            role: summary.role,
            hub: ws.hub.clone(),
        });
    }
    emit(app, WORKSPACES_EVENT, ());
    targets
}

pub fn start_saved_accounts<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let records: Vec<AccountRecord> = match state.accounts.lock() {
            Ok(accounts) => accounts.registry.accounts.clone(),
            Err(_) => return,
        };
        for record in records {
            let tokens = state.tokens.clone();
            let id = record.id.clone();
            let token = tauri::async_runtime::spawn_blocking(move || tokens.get(&id))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            match token {
                Ok(Some(token)) => match Client::new(&record.server) {
                    Ok(client) => {
                        start_engine(&app, &state, &record.id, client.with_token(token), true)
                    }
                    Err(e) => eprintln!("folio: {}: {e}", record.server),
                },
                Ok(None) => {
                    if let Ok(mut accounts) = state.accounts.lock() {
                        accounts.live.insert(record.id.clone(), Live::signed_out());
                    }
                }
                Err(e) => {
                    eprintln!(
                        "folio: couldn't read the sign-in for {} from the keychain: {e}",
                        record.server
                    );
                    if let Ok(mut accounts) = state.accounts.lock() {
                        let mut live = Live::signed_out();
                        live.status.message = Some(
                            "Folio couldn't read your sign-in from the system keychain. Sign in again."
                                .into(),
                        );
                        accounts.live.insert(record.id.clone(), live);
                    }
                }
            }
        }
        emit(&app, ACCOUNTS_EVENT, ());
    });
}

pub fn start_engine<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    account: &str,
    client: Client,
    remembered: bool,
) {
    let host = Arc::new(DesktopHost {
        app: app.clone(),
        account: account.to_owned(),
    });
    let engine = Engine::start(client.clone(), host);
    if let Ok(mut accounts) = state.accounts.lock() {
        let live = accounts
            .live
            .entry(account.to_owned())
            .or_insert_with(Live::signed_out);
        if let Some(old) = live.engine.replace(engine) {
            old.stop();
        }
        live.client = Some(client);
        live.remembered = remembered;
        live.status = Status {
            state: SyncState::Connecting,
            message: None,
            retry_in_ms: None,
        };
    }
}

pub fn stop_all(state: &AppState) {
    if let Ok(accounts) = state.accounts.lock() {
        for live in accounts.live.values() {
            if let Some(engine) = &live.engine {
                engine.stop();
            }
        }
    }
}

pub fn workspace_infos(state: &AppState) -> Vec<WorkspaceInfo> {
    let accounts = state.accounts.lock().ok();
    state
        .workspaces
        .all()
        .into_iter()
        .map(|ws| {
            let meta = ws.meta();
            let record = meta
                .account
                .as_deref()
                .and_then(|a| accounts.as_ref()?.registry.account(a));
            WorkspaceInfo {
                id: ws.id.clone(),
                name: meta.name,
                kind: ws.kind,
                role: meta.role,
                account_id: meta.account.clone(),
                server: record.map(|r| r.server.clone()),
                user: record.map(|r| r.user.clone()),
                status: meta.status,
            }
        })
        .collect()
}

fn account_infos(state: &AppState) -> CommandResult<Vec<AccountInfo>> {
    let accounts = state
        .accounts
        .lock()
        .map_err(|_| CommandError::StorePoisoned)?;
    Ok(accounts
        .registry
        .accounts
        .iter()
        .map(|r| {
            let live = accounts.live.get(&r.id);
            AccountInfo {
                id: r.id.clone(),
                server: r.server.clone(),
                server_name: r.server_name.clone(),
                user: r.user.clone(),
                admin: r.admin,
                status: live.map_or_else(|| Live::signed_out().status, |l| l.status.clone()),
                remembered: live.is_some_and(|l| l.remembered),
            }
        })
        .collect())
}

fn account_info(state: &AppState, id: &str) -> CommandResult<AccountInfo> {
    account_infos(state)?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| CommandError::BadRequest("that account is no longer signed in".into()))
}

pub(crate) fn client_for(
    state: &AppState,
    account: &str,
) -> CommandResult<(Client, Option<Engine>)> {
    let accounts = state
        .accounts
        .lock()
        .map_err(|_| CommandError::StorePoisoned)?;
    let live = accounts
        .live
        .get(account)
        .ok_or_else(|| CommandError::BadRequest("that account is no longer signed in".into()))?;
    let client = live
        .client
        .clone()
        .ok_or_else(|| CommandError::BadRequest("sign in to this server again first".into()))?;
    Ok((client, live.engine.clone()))
}

fn workspace_client(
    state: &AppState,
    workspace: &str,
) -> CommandResult<(String, Client, Option<Engine>)> {
    let ws = state.workspaces.get(workspace)?;
    let account = ws.meta().account.ok_or_else(|| {
        CommandError::BadRequest("the notes on this device aren't shared with a server".into())
    })?;
    let (client, engine) = client_for(state, &account)?;
    Ok((account, client, engine))
}

fn engine_for(state: &AppState, workspace: &str) -> Option<Engine> {
    let account = state.workspaces.find(workspace)?.meta().account?;
    let accounts = state.accounts.lock().ok()?;
    accounts.live.get(&account)?.engine.clone()
}

async fn refresh_now<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    account: &str,
) -> CommandResult<()> {
    let (client, engine) = client_for(state, account)?;
    let me = client.me().await?;
    apply_me(app, state, account, &me);
    if let Some(engine) = engine {
        engine.refresh();
    }
    Ok(())
}

async fn add_account<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    client: &Client,
    info: &ServerInfo,
    session: SessionResponse,
) -> CommandResult<String> {
    let id = {
        let mut accounts = state
            .accounts
            .lock()
            .map_err(|_| CommandError::StorePoisoned)?;
        let existing = accounts
            .registry
            .accounts
            .iter()
            .find(|a| a.server == client.server() && a.user.id == session.user.id)
            .map(|a| a.id.clone());
        let id = existing.unwrap_or_else(folio_core::ids::new_id);
        match accounts.registry.account_mut(&id) {
            Some(record) => {
                record.server_name = info.name.clone();
                record.user = session.user.clone();
            }
            None => accounts.registry.accounts.push(AccountRecord {
                id: id.clone(),
                server: client.server().to_owned(),
                server_name: info.name.clone(),
                user: session.user.clone(),
                admin: false,
                workspaces: Vec::new(),
            }),
        }
        accounts.registry.save(&state.data_dir)?;
        id
    };
    let tokens = state.tokens.clone();
    let (key, token) = (id.clone(), session.token.clone());
    let remembered = tauri::async_runtime::spawn_blocking(move || tokens.set(&key, &token))
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r)
        .inspect_err(|e| eprintln!("folio: couldn't save the sign-in in the keychain: {e}"))
        .is_ok();
    let authed = client.with_token(&session.token);
    if let Ok(me) = authed.me().await {
        apply_me(app, state, &id, &me);
    }
    start_engine(app, state, &id, authed, remembered);
    emit(app, ACCOUNTS_EVENT, ());
    Ok(id)
}

fn device_name() -> String {
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|h| h.trim().to_owned())
        .filter(|h| !h.is_empty());
    match host {
        Some(host) => format!("Folio on {host}"),
        None => "Folio desktop".into(),
    }
}

fn emit<R: Runtime, S: Serialize + Clone>(app: &AppHandle<R>, event: &str, payload: S) {
    if let Err(e) = app.emit(event, payload) {
        eprintln!("folio: couldn't announce {event}: {e}");
    }
}

#[tauri::command]
pub async fn workspaces(state: State<'_, AppState>) -> CommandResult<Vec<WorkspaceInfo>> {
    Ok(workspace_infos(&state))
}

#[tauri::command]
pub async fn accounts(state: State<'_, AppState>) -> CommandResult<Vec<AccountInfo>> {
    account_infos(&state)
}

#[tauri::command]
pub async fn check_server(address: String) -> CommandResult<ServerCheck> {
    let (client, info) = Client::reach(&address).await?;
    Ok(ServerCheck {
        server: client.server().to_owned(),
        name: info.name,
        open_signup: info.open_signup,
    })
}

#[tauri::command]
pub async fn sign_in<R: Runtime>(
    app: AppHandle<R>,
    address: String,
    username: String,
    password: String,
    state: State<'_, AppState>,
) -> CommandResult<AccountInfo> {
    let (client, info) = Client::reach(&address).await?;
    let session = client.login(&username, &password, &device_name()).await?;
    let id = add_account(&app, &state, &client, &info, session).await?;
    account_info(&state, &id)
}

#[tauri::command]
pub async fn sign_up<R: Runtime>(
    app: AppHandle<R>,
    address: String,
    account: NewAccount,
    state: State<'_, AppState>,
) -> CommandResult<AccountInfo> {
    let (client, info) = Client::reach(&address).await?;
    let session = client
        .signup(&SignupRequest {
            username: account.username.trim().to_owned(),
            name: account.name.filter(|n| !n.trim().is_empty()),
            password: account.password,
            device: Some(device_name()),
        })
        .await?;
    let id = add_account(&app, &state, &client, &info, session).await?;
    account_info(&state, &id)
}

#[tauri::command]
pub async fn sign_out<R: Runtime>(
    app: AppHandle<R>,
    account_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    if let Some(client) = forget_account(&app, &state, &account_id).await? {
        let _ = tokio_timeout(client.logout()).await;
    }
    Ok(())
}

pub(crate) async fn forget_account<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    account_id: &str,
) -> CommandResult<Option<Client>> {
    let (live, record) = {
        let mut accounts = state
            .accounts
            .lock()
            .map_err(|_| CommandError::StorePoisoned)?;
        let live = accounts.live.remove(account_id);
        let record = accounts.registry.account(account_id).cloned();
        accounts.registry.accounts.retain(|a| a.id != account_id);
        accounts.registry.save(&state.data_dir)?;
        (live, record)
    };
    if let Some(record) = &record {
        for ws in &record.workspaces {
            if state
                .workspaces
                .find(&ws.id)
                .is_some_and(|w| w.meta().account.as_deref() == Some(account_id))
            {
                state.workspaces.remove(&ws.id);
            }
        }
        if let Ok(mut presence) = state.presence.lock() {
            presence.retain(|(ws, _), _| !record.workspaces.iter().any(|w| &w.id == ws));
        }
    }
    let tokens = state.tokens.clone();
    let key = account_id.to_owned();
    let _ = tauri::async_runtime::spawn_blocking(move || tokens.delete(&key)).await;
    let client = live.and_then(|live| {
        if let Some(engine) = live.engine {
            engine.stop();
        }
        live.client
    });
    emit(app, ACCOUNTS_EVENT, ());
    emit(app, WORKSPACES_EVENT, ());
    Ok(client)
}

async fn tokio_timeout<F: std::future::Future>(f: F) -> Option<F::Output> {
    tokio::time::timeout(std::time::Duration::from_secs(5), f)
        .await
        .ok()
}

#[tauri::command]
pub async fn reconnect(account_id: String, state: State<'_, AppState>) -> CommandResult<()> {
    if let Ok((_, Some(engine))) = client_for(&state, &account_id) {
        engine.reconnect();
    }
    Ok(())
}

#[cfg(target_os = "android")]
pub fn check_connections(state: &AppState) {
    if let Ok(accounts) = state.accounts.lock() {
        for engine in accounts
            .live
            .values()
            .filter_map(|live| live.engine.as_ref())
        {
            engine.reconnect();
        }
    }
}

#[tauri::command]
pub async fn invite_details(
    link: String,
    state: State<'_, AppState>,
) -> CommandResult<InviteDetails> {
    let (server, code) = folio_sync::parse_invite(&link).ok_or_else(|| {
        CommandError::BadRequest(
            "That doesn't look like a Folio link. It ends with /invite/ and a code.".into(),
        )
    })?;
    let client = Client::new(&server)?;
    let info = client.server_info().await?;
    let invite = client.invite_info(&code).await?;
    let account_id = state.accounts.lock().ok().and_then(|accounts| {
        accounts
            .registry
            .accounts
            .iter()
            .find(|a| {
                a.server == client.server()
                    && accounts.live.get(&a.id).is_some_and(|l| l.client.is_some())
            })
            .map(|a| a.id.clone())
    });
    let already_member = invite
        .workspace
        .as_ref()
        .is_some_and(|w| state.workspaces.find(&w.id).is_some());
    Ok(InviteDetails {
        kind: invite.kind,
        user: invite.user,
        server: client.server().to_owned(),
        server_name: info.name,
        workspace: invite.workspace,
        role: invite.role,
        invited_by: invite.invited_by,
        expires_at: invite.expires_at,
        account_id,
        already_member,
    })
}

#[tauri::command]
pub async fn accept_invite<R: Runtime>(
    app: AppHandle<R>,
    link: String,
    account_id: Option<String>,
    account: Option<NewAccount>,
    password: Option<String>,
    state: State<'_, AppState>,
) -> CommandResult<Accepted> {
    let (server, code) = folio_sync::parse_invite(&link)
        .ok_or_else(|| CommandError::BadRequest("That isn't a Folio invite link.".into()))?;
    if let Some(account_id) = account_id {
        let (client, _) = client_for(&state, &account_id)?;
        let accepted = client
            .accept_invite(&code, &AcceptInvite::default())
            .await?;
        refresh_now(&app, &state, &account_id).await?;
        return Ok(Accepted {
            account_id,
            workspace_id: accepted.workspace.map(|w| w.id),
        });
    }
    let client = Client::new(&server)?;
    let info = client.server_info().await?;
    let accepted = client
        .accept_invite(
            &code,
            &AcceptInvite {
                account: account.map(|account| SignupRequest {
                    username: account.username.trim().to_owned(),
                    name: account.name.filter(|n| !n.trim().is_empty()),
                    password: account.password,
                    device: Some(device_name()),
                }),
                password,
                device: Some(device_name()),
            },
        )
        .await?;
    let session = accepted.session.ok_or_else(|| {
        CommandError::BadRequest("The server accepted the invite but didn't sign you in.".into())
    })?;
    let account_id = add_account(&app, &state, &client, &info, session).await?;
    Ok(Accepted {
        account_id,
        workspace_id: accepted.workspace.map(|w| w.id),
    })
}

#[tauri::command]
pub async fn create_shared_workspace<R: Runtime>(
    app: AppHandle<R>,
    account_id: String,
    name: String,
    state: State<'_, AppState>,
) -> CommandResult<String> {
    let (client, _) = client_for(&state, &account_id)?;
    let created = client.create_workspace(&name).await?;
    refresh_now(&app, &state, &account_id).await?;
    Ok(created.id)
}

#[tauri::command]
pub async fn rename_shared_workspace<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    name: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (account, client, _) = workspace_client(&state, &workspace_id)?;
    client.rename_workspace(&workspace_id, &name).await?;
    refresh_now(&app, &state, &account).await
}

#[tauri::command]
pub async fn leave_workspace<R: Runtime>(
    app: AppHandle<R>,
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (account, client, _) = workspace_client(&state, &workspace_id)?;
    let me = client.me().await?;
    client.remove_member(&workspace_id, &me.user.id).await?;
    refresh_now(&app, &state, &account).await
}

#[tauri::command]
pub async fn members(
    workspace_id: String,
    state: State<'_, AppState>,
) -> CommandResult<Vec<Member>> {
    let (_, client, _) = workspace_client(&state, &workspace_id)?;
    Ok(client.members(&workspace_id).await?)
}

#[tauri::command]
pub async fn set_member_role(
    workspace_id: String,
    user_id: String,
    role: Role,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (_, client, _) = workspace_client(&state, &workspace_id)?;
    Ok(client.set_role(&workspace_id, &user_id, role).await?)
}

#[tauri::command]
pub async fn remove_member(
    workspace_id: String,
    user_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let (_, client, _) = workspace_client(&state, &workspace_id)?;
    Ok(client.remove_member(&workspace_id, &user_id).await?)
}

#[tauri::command]
pub async fn create_invite(
    workspace_id: String,
    role: Role,
    state: State<'_, AppState>,
) -> CommandResult<CreatedInvite> {
    let (_, client, _) = workspace_client(&state, &workspace_id)?;
    Ok(client.create_invite(&workspace_id, role).await?)
}

#[tauri::command]
pub async fn open_presence(
    workspace_id: String,
    doc_id: String,
    on_update: Channel<InvokeResponseBody>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let engine = engine_for(&state, &workspace_id);
    state
        .presence
        .lock()
        .map_err(|_| CommandError::StorePoisoned)?
        .insert((workspace_id.clone(), doc_id.clone()), on_update);
    if let Some(engine) = engine {
        engine.query_presence(&workspace_id, &doc_id);
    }
    Ok(())
}

#[tauri::command]
pub async fn send_presence(request: Request<'_>, state: State<'_, AppState>) -> CommandResult<()> {
    let update = raw_body(&request)?;
    let workspace = header(&request, WORKSPACE_HEADER)
        .ok_or_else(|| CommandError::BadRequest(format!("missing {WORKSPACE_HEADER} header")))?;
    let doc = header(&request, DOC_HEADER)
        .ok_or_else(|| CommandError::BadRequest(format!("missing {DOC_HEADER} header")))?;
    if let Some(engine) = engine_for(&state, workspace) {
        engine.send_presence(workspace, doc, update.into_owned());
    }
    Ok(())
}

#[tauri::command]
pub async fn close_presence(
    workspace_id: String,
    doc_id: String,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    state
        .presence
        .lock()
        .map_err(|_| CommandError::StorePoisoned)?
        .remove(&(workspace_id, doc_id));
    Ok(())
}

pub struct Accounts {
    pub registry: crate::workspaces::Registry,
    pub live: HashMap<String, Live>,
}

impl Accounts {
    pub fn new(registry: crate::workspaces::Registry) -> Self {
        let live = registry
            .accounts
            .iter()
            .map(|a| (a.id.clone(), Live::starting()))
            .collect();
        Self { registry, live }
    }
}
