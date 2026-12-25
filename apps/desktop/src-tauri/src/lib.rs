mod accounts;
mod commands;
#[cfg(not(target_os = "android"))]
mod files;
mod links;
mod mirror;
mod people;
#[cfg(target_os = "android")]
mod phone;
#[cfg(not(target_os = "android"))]
mod updates;
mod workspaces;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use folio_core::hub::{DEFAULT_IDLE_COMPACTION, DEFAULT_INDEX_DELAY, WORK_BUDGET, lock};
use folio_core::{AttachmentStore, DocStore, Run};
use folio_protocol::api::Role;
use mirror::MirrorStatus;
use serde::Serialize;
use tauri::http::{Response, StatusCode, header};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Builder, Emitter, Manager, RunEvent, Runtime};
use tauri_plugin_deep_link::DeepLinkExt;

#[cfg(target_os = "android")]
use phone as files;
#[cfg(target_os = "android")]
use phone as updates;

use accounts::{Accounts, TokenStore};
use workspaces::{Kind, Registry, SharedMeta, WorkspaceState, Workspaces};

const ATTACHMENT_SCHEME: &str = "attachment";
const INDEX_CHANGED_EVENT: &str = "index-changed";
const MIRROR_STATUS_EVENT: &str = "mirror-status";
pub(crate) const MIRROR_FOLDER_KEY: &str = "mirror_folder";
const DATA_DIR_VAR: &str = "FOLIO_DATA_DIR";
const TICK: Duration = Duration::from_millis(250);
pub(crate) const BUSY_TICK: Duration = Duration::from_millis(10);

pub struct AppState {
    pub data_dir: PathBuf,
    pub attachments: Arc<AttachmentStore>,
    pub local_id: String,
    pub workspaces: Workspaces,
    pub accounts: Mutex<Accounts>,
    pub tokens: Arc<dyn TokenStore>,
    pub presence: Mutex<HashMap<(String, String), Channel<InvokeResponseBody>>>,
    pub notices: Mutex<Vec<String>>,
}

pub struct StartupProblem(pub String);

impl AppState {
    fn open(data_dir: &Path, tokens: Arc<dyn TokenStore>) -> folio_core::Result<Self> {
        let (registry, registry_problem) = Registry::load(data_dir);
        workspaces::sweep_removed(data_dir, &registry);
        let (store, repair) = DocStore::open_checked(data_dir.join("folio.db"))?;
        let state = Self::with_store(
            data_dir,
            store,
            AttachmentStore::open(data_dir.join("attachments"))?,
            registry,
            tokens,
        )?;
        if let Some(repair) = repair {
            state.notice(workspaces::repair_notice(
                workspaces::LOCAL_NAME,
                false,
                &repair,
            ));
        }
        if let Some(problem) = registry_problem {
            state.notice(problem);
        }
        Ok(state)
    }

    pub(crate) fn notice(&self, message: String) {
        eprintln!("folio: {message}");
        self.notices
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(message);
    }

    pub(crate) fn with_store(
        data_dir: &Path,
        store: DocStore,
        attachments: AttachmentStore,
        registry: Registry,
        tokens: Arc<dyn TokenStore>,
    ) -> folio_core::Result<Self> {
        let local_id = store.local_workspace_id()?;
        let local = WorkspaceState::open(
            &local_id,
            Kind::Local,
            store,
            SharedMeta {
                name: workspaces::LOCAL_NAME.into(),
                role: Role::Owner,
                account: None,
                status: None,
            },
        );
        let spaces = Workspaces::new(local);
        let mut notices = Vec::new();
        for (account, summary) in registry.synced() {
            match workspaces::open_store(data_dir, &account, &summary.id) {
                Ok((store, repair)) => {
                    if let Some(repair) = &repair {
                        notices.push(workspaces::repair_notice(&summary.name, true, repair));
                    }
                    spaces.insert(WorkspaceState::open(
                        &summary.id,
                        Kind::Shared,
                        store,
                        SharedMeta {
                            name: summary.name.clone(),
                            role: summary.role,
                            account: Some(account.clone()),
                            status: None,
                        },
                    ));
                }
                Err(e) => eprintln!("folio: couldn't open the copy of {}: {e}", summary.name),
            }
        }
        Ok(Self {
            data_dir: data_dir.to_path_buf(),
            attachments: Arc::new(attachments),
            local_id,
            workspaces: spaces,
            accounts: Mutex::new(Accounts::new(registry)),
            tokens,
            presence: Mutex::new(HashMap::new()),
            notices: Mutex::new(notices),
        })
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = platform_plugins(with_commands(Builder::default()))
        .plugin(tauri_plugin_deep_link::init())
        .manage(links::OpenedLink::default())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                links::receive(app.handle(), &urls);
            }
            let handle = app.handle().clone();
            app.deep_link()
                .on_open_url(move |event| links::receive(&handle, &event.urls()));
            let data_dir = match std::env::var_os(DATA_DIR_VAR) {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let opened = std::fs::create_dir_all(&data_dir)
                .map_err(folio_core::Error::from)
                .and_then(|()| AppState::open(&data_dir, token_store(app.handle())));
            match opened {
                Ok(state) => {
                    app.manage(state);
                    accounts::start_saved_accounts(app.handle());
                    spawn_background(app.handle().clone());
                }
                Err(e) => {
                    eprintln!("folio: couldn't open {}: {e}", data_dir.display());
                    app.manage(StartupProblem(format!(
                        "Folio couldn't open the folder where your notes are kept ({}): {e}.",
                        data_dir.display()
                    )));
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Folio failed to start");

    app.run(|app, event| match event {
        RunEvent::Exit => flush_all(app),
        #[cfg(target_os = "android")]
        RunEvent::WindowEvent {
            event: tauri::WindowEvent::Suspended,
            ..
        } => {
            let app = app.clone();
            std::thread::spawn(move || settle(&app));
        }
        #[cfg(target_os = "android")]
        RunEvent::WindowEvent {
            event: tauri::WindowEvent::Resumed,
            ..
        } => {
            if let Some(state) = app.try_state::<AppState>() {
                accounts::check_connections(&state);
            }
        }
        _ => {}
    });
}

#[cfg(not(target_os = "android"))]
fn platform_plugins(mut builder: Builder<tauri::Wry>) -> Builder<tauri::Wry> {
    if std::env::var_os(DATA_DIR_VAR).is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            links::show_window(app);
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updates::Updates::default())
}

#[cfg(target_os = "android")]
fn platform_plugins(builder: Builder<tauri::Wry>) -> Builder<tauri::Wry> {
    builder.plugin(phone::init())
}

#[cfg(not(target_os = "android"))]
fn token_store(_: &AppHandle) -> Arc<dyn TokenStore> {
    Arc::new(accounts::Keychain)
}

#[cfg(target_os = "android")]
fn token_store(app: &AppHandle) -> Arc<dyn TokenStore> {
    Arc::new(phone::Keystore::new(app))
}

pub(crate) fn flush_all<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    accounts::stop_all(&state);
    settle(app);
}

fn settle<R: Runtime>(app: &AppHandle<R>) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    for ws in state.workspaces.all() {
        {
            let mut hub = lock(&ws.hub);
            log_errors("indexing", &hub.index_recent(WORK_BUDGET));
            log_errors("compacting", &hub.compact_all());
        }
        sync_mirror(app, &state, &ws, Instant::now(), true);
    }
}

pub(crate) fn sync_mirror<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    ws: &WorkspaceState,
    now: Instant,
    force: bool,
) {
    let changed = lock(&ws.hub).take_changed();
    let Ok(mut guard) = ws.mirror.lock() else {
        return;
    };
    let Some(mirror) = guard.as_mut() else {
        return;
    };
    mirror.note_changes(changed, now);
    let wanted = if force {
        mirror.has_work()
    } else {
        mirror.is_due(now)
    };
    if !wanted {
        return;
    }
    let result = mirror
        .plan(&ws.hub, &state.attachments, &ws.id)
        .and_then(|plan| mirror.apply(plan, &state.attachments));
    if let Err(e) = &result {
        eprintln!("folio: updating the Markdown mirror failed: {e}");
        mirror.fail(e, now);
    }
    let status = mirror.status().clone();
    drop(guard);
    announce_mirror(app, &ws.id, &status);
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct MirrorEvent<'a> {
    workspace_id: &'a str,
    status: &'a MirrorStatus,
}

pub(crate) fn announce_mirror<R: Runtime>(
    app: &AppHandle<R>,
    workspace: &str,
    status: &MirrorStatus,
) {
    let event = MirrorEvent {
        workspace_id: workspace,
        status,
    };
    if let Err(e) = app.emit(MIRROR_STATUS_EVENT, event) {
        eprintln!("folio: couldn't announce the mirror status: {e}");
    }
}

pub(crate) fn report_index_run<R: Runtime>(app: &AppHandle<R>, ws: &WorkspaceState, run: &Run) {
    log_errors("indexing", run);
    if run.done > 0 {
        ws.index_changed.store(true, Ordering::Relaxed);
    }
    if run.remaining == 0
        && ws.index_changed.swap(false, Ordering::Relaxed)
        && let Err(e) = app.emit(INDEX_CHANGED_EVENT, &ws.id)
    {
        eprintln!("folio: couldn't announce index changes: {e}");
    }
}

fn log_errors(work: &str, run: &Run) {
    for (doc_id, e) in &run.errors {
        eprintln!("folio: {work} {doc_id} failed: {e}");
    }
}

fn with_commands<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::startup_problem,
            commands::startup_notices,
            updates::updates_enabled,
            updates::check_for_update,
            updates::install_update,
            commands::workspace,
            commands::local_workspace_id,
            commands::load_doc,
            commands::open_doc,
            commands::close_doc,
            commands::apply_update,
            commands::delete_doc,
            commands::put_attachment,
            commands::search,
            commands::backlinks,
            commands::tags,
            commands::pages_with_tag,
            commands::tasks,
            commands::database_rows,
            commands::page_edited_at,
            commands::rebuild_index,
            commands::mirror_status,
            files::choose_mirror_folder,
            files::stop_mirror,
            files::open_mirror_folder,
            files::export_page,
            files::export_workspace,
            files::import_folder,
            commands::check_transfer,
            commands::transfer_pages,
            files::print_page,
            #[cfg(target_os = "android")]
            phone::screen_edges,
            #[cfg(target_os = "android")]
            phone::set_look,
            #[cfg(target_os = "android")]
            phone::show_keyboard,
            #[cfg(target_os = "android")]
            phone::take_arrival,
            #[cfg(target_os = "android")]
            phone::arrived_picture,
            #[cfg(target_os = "android")]
            phone::share_page,
            links::take_opened_link,
            people::devices,
            people::sign_out_device,
            people::create_device_link,
            people::change_password,
            people::delete_account,
            people::people,
            people::invite_person,
            people::create_reset_link,
            people::set_admin,
            people::remove_person,
            accounts::workspaces,
            accounts::accounts,
            accounts::check_server,
            accounts::sign_in,
            accounts::sign_up,
            accounts::sign_out,
            accounts::reconnect,
            accounts::invite_details,
            accounts::accept_invite,
            accounts::create_shared_workspace,
            accounts::rename_shared_workspace,
            accounts::leave_workspace,
            accounts::members,
            accounts::set_member_role,
            accounts::remove_member,
            accounts::create_invite,
            accounts::open_presence,
            accounts::send_presence,
            accounts::close_presence,
        ])
        .register_asynchronous_uri_scheme_protocol(ATTACHMENT_SCHEME, |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || {
                let response = match app.try_state::<AppState>() {
                    Some(state) => attachment_response(&state.attachments, request.uri().path()),
                    None => plain(StatusCode::SERVICE_UNAVAILABLE, "starting up"),
                };
                responder.respond(response);
            });
        })
}

fn spawn_background<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || {
        let mut busy = false;
        loop {
            std::thread::sleep(if busy { BUSY_TICK } else { TICK });
            busy = false;
            let state = app.state::<AppState>();
            let now = Instant::now();
            for ws in state.workspaces.all() {
                let compacted =
                    lock(&ws.hub).compact_idle(now, DEFAULT_IDLE_COMPACTION, WORK_BUDGET);
                log_errors("compacting", &compacted);
                let indexed = lock(&ws.hub).index_idle(now, DEFAULT_INDEX_DELAY, WORK_BUDGET);
                report_index_run(&app, &ws, &indexed);
                busy |= compacted.remaining > 0 || indexed.remaining > 0;
                sync_mirror(&app, &state, &ws, now, false);
            }
        }
    });
}

fn attachment_response(store: &AttachmentStore, path: &str) -> Response<Vec<u8>> {
    match store.get(path.trim_start_matches('/')) {
        Ok(Some((bytes, mime))) => Response::builder()
            .header(header::CONTENT_TYPE, mime)
            .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
            .header("X-Content-Type-Options", "nosniff")
            .body(bytes)
            .expect("static headers are valid"),
        Ok(None) => plain(StatusCode::NOT_FOUND, "attachment not found"),
        Err(folio_core::Error::InvalidAttachmentId) => {
            plain(StatusCode::BAD_REQUEST, "invalid attachment id")
        }
        Err(e) => plain(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()),
    }
}

fn plain(status: StatusCode, message: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(message.as_bytes().to_vec())
        .expect("static headers are valid")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::http::{HeaderMap, HeaderValue};
    use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
    use tauri::test::{
        INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
    };
    use tauri::webview::InvokeRequest;
    use tauri::{App, WebviewWindow, WebviewWindowBuilder};
    use yrs::updates::decoder::Decode;
    use yrs::{
        Any, GetString, Map, MapPrelim, ReadTxn, StateVector, Text, Transact, Update, Xml,
        XmlElementPrelim, XmlFragment, XmlTextPrelim,
    };

    const DOC: &str = "0199a0c4-0000-7000-8000-0000000000aa";

    struct TestApp {
        app: App<MockRuntime>,
        window: WebviewWindow<MockRuntime>,
        _dir: tempfile::TempDir,
    }

    fn app() -> TestApp {
        let dir = tempfile::tempdir().unwrap();
        let app = with_commands(mock_builder())
            .manage(
                AppState::with_store(
                    dir.path(),
                    DocStore::open_in_memory().unwrap(),
                    AttachmentStore::open(dir.path().join("attachments")).unwrap(),
                    Registry::default(),
                    Arc::new(accounts::MemoryTokens::default()),
                )
                .unwrap(),
            )
            .build(mock_context(noop_assets()))
            .unwrap();
        let window = WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        TestApp {
            app,
            window,
            _dir: dir,
        }
    }

    fn invoke(
        window: &WebviewWindow<MockRuntime>,
        cmd: &str,
        body: InvokeBody,
        mut headers: HeaderMap,
    ) -> Result<InvokeResponseBody, serde_json::Value> {
        let local = window.state::<AppState>().local_id.clone();
        let body = match body {
            InvokeBody::Json(serde_json::Value::Object(mut args)) => {
                args.entry("workspaceId").or_insert(local.clone().into());
                InvokeBody::Json(serde_json::Value::Object(args))
            }
            InvokeBody::Json(serde_json::Value::Null) => {
                InvokeBody::Json(serde_json::json!({ "workspaceId": local }))
            }
            other => other,
        };
        if !headers.contains_key("folio-workspace-id") {
            headers.insert("folio-workspace-id", HeaderValue::from_str(&local).unwrap());
        }
        get_ipc_response(
            window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: CallbackFn(0),
                error: CallbackFn(1),
                url: "tauri://localhost".parse().unwrap(),
                body,
                headers,
                invoke_key: INVOKE_KEY.into(),
            },
        )
    }

    fn doc_header(id: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert("folio-doc-id", HeaderValue::from_str(id).unwrap());
        headers
    }

    fn text_of(bytes: &[u8]) -> String {
        let doc = yrs::Doc::new();
        doc.transact_mut()
            .apply_update(Update::decode_v1(bytes).unwrap())
            .unwrap();
        let text = doc.get_or_insert_text("content");
        text.get_string(&doc.transact())
    }

    fn update_with_text(s: &str) -> Vec<u8> {
        let doc = yrs::Doc::new();
        doc.get_or_insert_text("content")
            .insert(&mut doc.transact_mut(), 0, s);
        doc.transact()
            .encode_state_as_update_v1(&StateVector::default())
    }

    #[test]
    fn phones_send_bytes_as_text() {
        use base64::Engine;
        let TestApp { window, .. } = app();
        let update =
            base64::engine::general_purpose::STANDARD.encode(update_with_text("from a phone"));
        invoke(
            &window,
            "apply_update",
            InvokeBody::Json(serde_json::json!({ "base64": update })),
            doc_header(DOC),
        )
        .unwrap();
        let state = invoke(
            &window,
            "load_doc",
            InvokeBody::Json(serde_json::json!({ "docId": DOC })),
            HeaderMap::new(),
        )
        .unwrap();
        let InvokeResponseBody::Raw(state) = state else {
            panic!("load_doc answers with bytes");
        };
        assert_eq!(text_of(&state), "from a phone");
        assert!(
            invoke(
                &window,
                "apply_update",
                InvokeBody::Json(serde_json::json!({ "base64": "not base64!" })),
                doc_header(DOC),
            )
            .is_err()
        );
    }

    #[test]
    fn updates_round_trip_through_ipc() {
        let TestApp { window, .. } = app();

        let sent = invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(update_with_text("hello from the editor")),
            doc_header(DOC),
        );
        assert!(sent.is_ok(), "apply_update failed: {sent:?}");

        let loaded = invoke(
            &window,
            "load_doc",
            InvokeBody::Json(serde_json::json!({ "docId": DOC })),
            HeaderMap::new(),
        )
        .unwrap();
        let InvokeResponseBody::Raw(bytes) = loaded else {
            panic!("load_doc should return raw bytes, got {loaded:?}");
        };
        assert_eq!(text_of(&bytes), "hello from the editor");
    }

    fn meta_update(pages: &[(&str, &str)]) -> Vec<u8> {
        let doc = yrs::Doc::new();
        let map = doc.get_or_insert_map("pages");
        let mut txn = doc.transact_mut();
        for (id, title) in pages {
            map.insert(
                &mut txn,
                *id,
                MapPrelim::from([
                    ("title".to_owned(), Any::from(*title)),
                    ("parentId".to_owned(), Any::Null),
                    ("trashedAt".to_owned(), Any::Null),
                ]),
            );
        }
        txn.encode_state_as_update_v1(&StateVector::default())
    }

    fn page_update(text: &str, link_to: Option<&str>) -> Vec<u8> {
        let doc = yrs::Doc::new();
        let root = doc.get_or_insert_xml_fragment("content");
        let mut txn = doc.transact_mut();
        let p = root.push_back(&mut txn, XmlElementPrelim::empty("paragraph"));
        p.push_back(&mut txn, XmlTextPrelim::new(text));
        if let Some(target) = link_to {
            let link = p.push_back(&mut txn, XmlElementPrelim::empty("pageLink"));
            link.insert_attribute(&mut txn, "pageId", target);
        }
        txn.encode_state_as_update_v1(&StateVector::default())
    }

    fn json(
        window: &WebviewWindow<MockRuntime>,
        cmd: &str,
        args: serde_json::Value,
    ) -> serde_json::Value {
        invoke(window, cmd, InvokeBody::Json(args), HeaderMap::new())
            .unwrap()
            .deserialize()
            .unwrap()
    }

    #[test]
    fn search_backlinks_and_tags_over_ipc() {
        let TestApp { window, .. } = app();
        let send = |doc: &str, update: Vec<u8>| {
            invoke(
                &window,
                "apply_update",
                InvokeBody::Raw(update),
                doc_header(doc),
            )
            .unwrap();
        };
        send("ws", meta_update(&[("a", "Camping"), ("b", "Gear list")]));
        send(
            "a",
            page_update("Pack the stove for #trip, see ", Some("b")),
        );
        send("b", page_update("Tent and stove", None));

        let hits = json(&window, "search", serde_json::json!({ "query": "stove" }));
        let ids: Vec<&str> = hits
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["pageId"].as_str().unwrap())
            .collect();
        assert_eq!(ids.len(), 2);
        assert!(
            hits[0]["snippet"]
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["hit"].is_string())
        );

        let backlinks = json(&window, "backlinks", serde_json::json!({ "pageId": "b" }));
        assert_eq!(backlinks[0]["pageId"], "a");
        assert_eq!(
            backlinks[0]["contexts"][0][1],
            serde_json::json!({ "link": "b" })
        );

        let tags = json(&window, "tags", serde_json::json!({}));
        assert_eq!(tags, serde_json::json!([{ "name": "trip", "count": 1 }]));
        let tagged = json(
            &window,
            "pages_with_tag",
            serde_json::json!({ "tag": "trip" }),
        );
        assert_eq!(tagged, serde_json::json!(["a"]));

        invoke(
            &window,
            "rebuild_index",
            InvokeBody::default(),
            HeaderMap::new(),
        )
        .unwrap();
        let again = json(
            &window,
            "search",
            serde_json::json!({ "query": "tent", "limit": 5 }),
        );
        assert_eq!(again[0]["pageId"], "b");
    }

    #[test]
    fn tasks_over_ipc() {
        let TestApp { window, .. } = app();
        let send = |doc: &str, update: Vec<u8>| {
            invoke(
                &window,
                "apply_update",
                InvokeBody::Raw(update),
                doc_header(doc),
            )
            .unwrap();
        };
        send("ws", meta_update(&[("a", "Chores")]));
        let doc = yrs::Doc::new();
        let root = doc.get_or_insert_xml_fragment("content");
        {
            let mut txn = doc.transact_mut();
            let list = root.push_back(&mut txn, XmlElementPrelim::empty("taskList"));
            let item = list.push_back(&mut txn, XmlElementPrelim::empty("taskItem"));
            item.insert_attribute(&mut txn, "checked", false);
            let p = item.push_back(&mut txn, XmlElementPrelim::empty("paragraph"));
            p.push_back(&mut txn, XmlTextPrelim::new("Water plants "));
            let due = p.push_back(&mut txn, XmlElementPrelim::empty("dueDate"));
            due.insert_attribute(&mut txn, "date", "2026-10-05");
        }
        send(
            "a",
            doc.transact()
                .encode_state_as_update_v1(&StateVector::default()),
        );

        let tasks = json(&window, "tasks", serde_json::json!({}));
        assert_eq!(
            tasks,
            serde_json::json!([{
                "pageId": "a",
                "position": 0,
                "text": [{ "text": "Water plants" }],
                "checked": false,
                "due": "2026-10-05",
            }])
        );
    }

    #[test]
    fn database_rows_over_ipc() {
        let TestApp { window, .. } = app();
        let send = |doc: &str, update: Vec<u8>| {
            invoke(
                &window,
                "apply_update",
                InvokeBody::Raw(update),
                doc_header(doc),
            )
            .unwrap();
        };
        let meta = yrs::Doc::new();
        let pages = meta.get_or_insert_map("pages");
        {
            let mut txn = meta.transact_mut();
            for (id, parent, order) in [
                ("db", None, "a0"),
                ("r1", Some("db"), "a1"),
                ("r2", Some("db"), "a2"),
            ] {
                pages.insert(
                    &mut txn,
                    id,
                    MapPrelim::from([
                        ("title".to_owned(), Any::from(id)),
                        ("parentId".to_owned(), parent.map_or(Any::Null, Any::from)),
                        ("order".to_owned(), Any::from(order)),
                        (
                            "kind".to_owned(),
                            Any::from(if parent.is_some() { "page" } else { "database" }),
                        ),
                        ("createdAt".to_owned(), Any::from(1_790_000_000_000.0)),
                        ("trashedAt".to_owned(), Any::Null),
                    ]),
                );
            }
        }
        send(
            "ws",
            meta.transact()
                .encode_state_as_update_v1(&StateVector::default()),
        );
        for (id, points) in [("r1", 2.0), ("r2", 7.0)] {
            let doc = yrs::Doc::new();
            doc.get_or_insert_map("props")
                .insert(&mut doc.transact_mut(), "pts", points);
            send(
                id,
                doc.transact()
                    .encode_state_as_update_v1(&StateVector::default()),
            );
        }

        let rows = json(
            &window,
            "database_rows",
            serde_json::json!({
                "databaseId": "db",
                "query": {
                    "properties": { "pts": { "type": "number" } },
                    "sort": { "property": "pts", "descending": true },
                    "utcOffset": -300,
                },
            }),
        );
        assert_eq!(rows[0]["id"], "r2");
        assert_eq!(rows[0]["props"]["pts"], 7.0);
        assert_eq!(rows[1]["id"], "r1");
        assert!(rows[0]["editedAt"].as_i64().unwrap() >= rows[0]["createdAt"].as_i64().unwrap());

        let edited = json(
            &window,
            "page_edited_at",
            serde_json::json!({ "pageId": "r1" }),
        );
        assert!(edited.as_i64().is_some_and(|t| t > 1_790_000_000_000));
        let never = json(
            &window,
            "page_edited_at",
            serde_json::json!({ "pageId": "nope" }),
        );
        assert!(never.is_null());

        let bad = invoke(
            &window,
            "database_rows",
            InvokeBody::Json(serde_json::json!({
                "databaseId": "db",
                "query": { "filters": [{ "property": "pts", "op": "sideways" }] },
            })),
            HeaderMap::new(),
        );
        assert!(bad.is_err(), "unknown operators are rejected");
    }

    #[test]
    fn the_private_notes_are_listed_first_and_never_shared() {
        let TestApp { window, .. } = app();
        let list = json(&window, "workspaces", serde_json::json!({}));
        let local = &list[0];
        assert_eq!(local["kind"], "local");
        assert_eq!(local["name"], "My Notes");
        assert_eq!(local["role"], "owner");
        assert!(local["accountId"].is_null() && local["server"].is_null());
        assert!(
            local["id"].as_str().is_some_and(|id| id.len() == 36),
            "{local}"
        );

        let id = json(&window, "local_workspace_id", serde_json::json!({}));
        assert_eq!(id, local["id"]);
        assert_eq!(
            json(&window, "workspace", serde_json::json!({}))["id"],
            local["id"]
        );
        let missing = invoke(
            &window,
            "load_doc",
            InvokeBody::Json(serde_json::json!({ "workspaceId": "nope", "docId": DOC })),
            HeaderMap::new(),
        )
        .unwrap_err();
        assert!(
            missing.as_str().unwrap().contains("isn't on this device"),
            "{missing}"
        );
    }

    #[test]
    fn viewers_cannot_write_to_a_shared_workspace() {
        let TestApp { app, window, .. } = app();
        let state = app.state::<AppState>();
        let ws = "0199a0c4-0000-7000-8000-0000000000ff";
        state.workspaces.insert(WorkspaceState::open(
            ws,
            Kind::Shared,
            DocStore::open_in_memory().unwrap(),
            SharedMeta {
                name: "Shared".into(),
                role: Role::Viewer,
                account: Some("acct".into()),
                status: None,
            },
        ));
        let mut headers = doc_header(DOC);
        headers.insert("folio-workspace-id", HeaderValue::from_str(ws).unwrap());
        let refused = invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(update_with_text("nope")),
            headers.clone(),
        )
        .unwrap_err();
        assert_eq!(refused, "You can only view this workspace.");
        assert!(
            invoke(
                &window,
                "delete_doc",
                InvokeBody::Json(serde_json::json!({ "workspaceId": ws, "docId": DOC })),
                HeaderMap::new(),
            )
            .is_err()
        );
        assert!(
            invoke(
                &window,
                "put_attachment",
                InvokeBody::Raw(b"\x89PNG\r\n\x1a\nx".to_vec()),
                headers,
            )
            .is_err()
        );
        let read = invoke(
            &window,
            "load_doc",
            InvokeBody::Json(serde_json::json!({ "workspaceId": ws, "docId": DOC })),
            HeaderMap::new(),
        );
        assert!(read.is_ok());
        let list = json(&window, "workspaces", serde_json::json!({}));
        assert_eq!(list[1]["role"], "viewer");
        assert_eq!(list[1]["kind"], "shared");
    }

    #[test]
    fn delete_doc_removes_content() {
        let TestApp { window, .. } = app();
        invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(update_with_text("temporary")),
            doc_header(DOC),
        )
        .unwrap();
        invoke(
            &window,
            "delete_doc",
            InvokeBody::Json(serde_json::json!({ "docId": DOC })),
            HeaderMap::new(),
        )
        .unwrap();
        let InvokeResponseBody::Raw(bytes) = invoke(
            &window,
            "load_doc",
            InvokeBody::Json(serde_json::json!({ "docId": DOC })),
            HeaderMap::new(),
        )
        .unwrap() else {
            panic!("expected raw bytes");
        };
        assert_eq!(text_of(&bytes), "");
    }

    #[test]
    fn attachments_are_stored_and_served() {
        let TestApp { app, window, .. } = app();
        let png = b"\x89PNG\r\n\x1a\nfake image body".to_vec();
        let info: serde_json::Value = invoke(
            &window,
            "put_attachment",
            InvokeBody::Raw(png.clone()),
            HeaderMap::new(),
        )
        .unwrap()
        .deserialize()
        .unwrap();
        assert_eq!(info["mime"], "image/png");
        let id = info["id"].as_str().unwrap();

        let state = app.state::<AppState>();
        let ok = attachment_response(&state.attachments, &format!("/{id}"));
        assert_eq!(ok.status(), StatusCode::OK);
        assert_eq!(ok.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(ok.body(), &png);

        let missing = attachment_response(&state.attachments, &format!("/{}", "0".repeat(64)));
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        let escape = attachment_response(&state.attachments, "/../folio.db");
        assert_eq!(escape.status(), StatusCode::BAD_REQUEST);

        let text = invoke(
            &window,
            "put_attachment",
            InvokeBody::Raw(b"just text".to_vec()),
            HeaderMap::new(),
        )
        .unwrap_err();
        assert!(text.as_str().unwrap().contains("images"), "{text}");
    }

    #[test]
    fn apply_update_needs_a_doc_id_header() {
        let TestApp { window, .. } = app();
        let err = invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(update_with_text("x")),
            HeaderMap::new(),
        )
        .unwrap_err();
        assert!(err.as_str().unwrap().contains("folio-doc-id"), "{err}");
    }

    #[test]
    fn apply_update_rejects_json_and_garbage() {
        let TestApp { window, .. } = app();
        let json = invoke(
            &window,
            "apply_update",
            InvokeBody::Json(serde_json::json!({ "update": [1, 2, 3] })),
            doc_header(DOC),
        );
        assert!(json.is_err());

        let garbage = invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(vec![0xff, 0xff, 0xff]),
            doc_header(DOC),
        )
        .unwrap_err();
        assert!(
            garbage
                .as_str()
                .unwrap()
                .contains("a change couldn't be read, so it wasn't saved"),
            "{garbage}"
        );
    }

    #[test]
    fn the_mirror_is_off_until_a_folder_is_chosen() {
        let TestApp { app, window, _dir } = app();
        let status = json(&window, "mirror_status", serde_json::json!({}));
        assert_eq!(status["folder"], serde_json::Value::Null);

        let root = _dir.path().join("mirror");
        std::fs::create_dir_all(&root).unwrap();
        let state = app.state::<AppState>();
        let ws = state.workspaces.get(&state.local_id).unwrap();
        *ws.mirror.lock().unwrap() = Some(mirror::Mirror::open(&root).unwrap());
        invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(meta_update(&[(
                "0199a0c4-0000-7000-8000-0000000000a1",
                "Mirrored",
            )])),
            doc_header(&state.local_id),
        )
        .unwrap();
        sync_mirror(app.handle(), &state, &ws, Instant::now(), true);
        assert!(root.join("Mirrored.md").is_file());
        let status = json(&window, "mirror_status", serde_json::json!({}));
        assert_eq!(status["pages"], 1);
        assert!(status["lastSynced"].is_number());

        json(&window, "stop_mirror", serde_json::json!({}));
        assert_eq!(
            json(&window, "mirror_status", serde_json::json!({}))["folder"],
            serde_json::Value::Null
        );
        assert!(
            root.join("Mirrored.md").is_file(),
            "stopping leaves the files in place"
        );
    }

    #[test]
    fn app_info_reports_versions() {
        let TestApp { window, .. } = app();
        let info: serde_json::Value =
            invoke(&window, "app_info", InvokeBody::default(), HeaderMap::new())
                .unwrap()
                .deserialize()
                .unwrap();
        assert_eq!(info["protocolVersion"], folio_protocol::PROTOCOL_VERSION);
        assert!(info["version"].is_string());
    }

    struct LiveServer {
        url: String,
        state: folio_server::AppState,
        _dir: tempfile::TempDir,
    }

    fn live_server() -> LiveServer {
        let dir = tempfile::tempdir().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        listener.set_nonblocking(true).unwrap();
        let config = folio_server::Config {
            listen: addr.clone(),
            ..Default::default()
        };
        let state = folio_server::State::open(dir.path(), config).unwrap();
        let serving = state.clone();
        tauri::async_runtime::spawn(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            folio_server::serve(listener, serving, std::future::pending::<()>())
                .await
                .unwrap();
        });
        LiveServer {
            url: format!("http://{addr}"),
            state,
            _dir: dir,
        }
    }

    impl LiveServer {
        fn user(&self, username: &str, password_hash: &str) -> String {
            self.state
                .db
                .with(|c| {
                    folio_server::accounts::insert_user(c, username, username, password_hash)
                        .map(|u| u.id)
                })
                .unwrap()
        }

        fn workspace(&self, name: &str, owner: &str) -> String {
            self.state
                .db
                .with(|c| folio_server::workspaces::create(c, name, owner))
                .unwrap()
        }

        fn stored_titles(&self, workspace: &str) -> Vec<String> {
            let key = folio_protocol::DocKey::new(workspace, workspace).unwrap();
            let (doc, _) = self
                .state
                .db
                .with(|c| folio_server::docs::load(c, &key))
                .unwrap();
            folio_core::extract::page_entries(&doc)
                .unwrap_or_default()
                .into_iter()
                .map(|e| e.title)
                .collect()
        }
    }

    fn wait_until(what: &str, mut check: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !check() {
            assert!(Instant::now() < deadline, "timed out waiting until {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn signing_in_syncs_workspaces_and_invites_add_more() {
        let TestApp { app, window, _dir } = app();
        let server = live_server();
        let hash = folio_server::accounts::hash_password("correct horse").unwrap();
        let ann = server.user("ann", &hash);
        let shared = server.workspace("Trip", &ann);

        let wrong = invoke(
            &window,
            "sign_in",
            InvokeBody::Json(serde_json::json!({
                "address": server.url, "username": "ann", "password": "nope",
            })),
            HeaderMap::new(),
        )
        .unwrap_err();
        assert!(
            wrong.as_str().unwrap().to_lowercase().contains("password"),
            "{wrong}"
        );

        let account = json(
            &window,
            "sign_in",
            serde_json::json!({ "address": server.url, "username": "ann", "password": "correct horse" }),
        );
        assert_eq!(account["user"]["username"], "ann");
        assert_eq!(account["remembered"], true);
        let list = json(&window, "workspaces", serde_json::json!({}));
        let trip = list
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == shared.as_str())
            .expect("the shared workspace is listed right after signing in");
        assert_eq!(trip["kind"], "shared");
        assert_eq!(trip["role"], "owner");
        assert_eq!(trip["user"]["username"], "ann");

        let account_id = account["id"].as_str().unwrap().to_owned();
        let state = app.state::<AppState>();
        wait_until("the workspace is synced", || {
            state
                .workspaces
                .find(&shared)
                .and_then(|w| w.meta().status)
                .is_some_and(|s| s.state == folio_sync::State::Synced)
        });
        let mut headers = doc_header(&shared);
        headers.insert(
            "folio-workspace-id",
            HeaderValue::from_str(&shared).unwrap(),
        );
        invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(meta_update(&[(
                "0199a0c4-0000-7000-8000-0000000000c1",
                "Packing list",
            )])),
            headers,
        )
        .unwrap();
        wait_until("the server has the new page", || {
            server.stored_titles(&shared) == ["Packing list"]
        });

        let other_owner = server.user("bea", &hash);
        let second = server.workspace("Book club", &other_owner);
        let invite = server
            .state
            .db
            .with(|c| {
                folio_server::invites::create(
                    c,
                    Some((&second, folio_protocol::api::Role::Viewer)),
                    Some(&other_owner),
                    1,
                    7,
                )
            })
            .unwrap();
        let link = format!("{}/invite/{}", server.url, invite.1);
        let details = json(
            &window,
            "invite_details",
            serde_json::json!({ "link": link }),
        );
        assert_eq!(details["workspace"]["name"], "Book club");
        assert_eq!(details["role"], "viewer");
        assert_eq!(details["accountId"], account_id.as_str());
        assert_eq!(details["alreadyMember"], false);

        let accepted = json(
            &window,
            "accept_invite",
            serde_json::json!({ "link": link, "accountId": account_id }),
        );
        assert_eq!(accepted["workspaceId"], second.as_str());
        let list = json(&window, "workspaces", serde_json::json!({}));
        let club = list
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == second.as_str())
            .expect("the invited workspace is listed right away");
        assert_eq!(club["role"], "viewer");

        let created = json(
            &window,
            "create_shared_workspace",
            serde_json::json!({ "accountId": account_id, "name": "Garden" }),
        );
        let created = created.as_str().unwrap().to_owned();
        let invite = json(
            &window,
            "create_invite",
            serde_json::json!({ "workspaceId": created, "role": "editor" }),
        );
        assert!(invite["url"].as_str().unwrap().contains("/invite/"));
        let members = json(
            &window,
            "members",
            serde_json::json!({ "workspaceId": created }),
        );
        assert_eq!(members[0]["user"]["username"], "ann");
        assert_eq!(members[0]["role"], "owner");

        json(
            &window,
            "sign_out",
            serde_json::json!({ "accountId": account_id }),
        );
        let list = json(&window, "workspaces", serde_json::json!({}));
        assert_eq!(
            list.as_array().unwrap().len(),
            1,
            "only the private notes remain: {list}"
        );
        assert_eq!(
            json(&window, "accounts", serde_json::json!({})),
            serde_json::json!([])
        );
        assert!(state.tokens.get(&account_id).unwrap().is_none());
    }

    fn page_uuid(n: usize) -> String {
        format!("0199a0c4-0000-7000-8000-{n:012}")
    }

    #[test]
    fn my_notes_move_to_a_server_and_come_back() {
        const PAGES: usize = 1_000;
        let TestApp { app, window, _dir } = app();
        let state = app.state::<AppState>();
        let server = live_server();
        let hash = folio_server::accounts::hash_password("correct horse").unwrap();
        server.user("ann", &hash);
        let account = json(
            &window,
            "sign_in",
            serde_json::json!({ "address": server.url, "username": "ann", "password": "correct horse" }),
        );
        let account_id = account["id"].as_str().unwrap().to_owned();
        let shared = json(
            &window,
            "create_shared_workspace",
            serde_json::json!({ "accountId": account_id, "name": "Everywhere" }),
        );
        let shared = shared.as_str().unwrap().to_owned();

        let local = state.workspaces.get(&state.local_id).unwrap();
        let ids: Vec<String> = (0..PAGES).map(page_uuid).collect();
        let titles: Vec<String> = (0..PAGES).map(|n| format!("Page {n}")).collect();
        let pages: Vec<(&str, &str)> = ids
            .iter()
            .zip(&titles)
            .map(|(id, title)| (id.as_str(), title.as_str()))
            .collect();
        {
            let mut hub = lock(&local.hub);
            hub.apply_update(&state.local_id, &meta_update(&pages), None)
                .unwrap();
            for (n, id) in ids.iter().enumerate() {
                let link = ids.get(n + 1).map(String::as_str);
                hub.apply_update(id, &page_update(&format!("Words {n}"), link), None)
                    .unwrap();
            }
        }

        let started = std::time::Instant::now();
        let moved = json(
            &window,
            "transfer_pages",
            serde_json::json!({
                "workspaceId": state.local_id,
                "request": { "pages": null, "withInner": true },
                "targetId": shared,
                "parent": null,
                "wrapIn": null,
                "remove": true,
            }),
        );
        eprintln!("moved {PAGES} pages in {:?}", started.elapsed());
        assert_eq!(moved["pages"], PAGES);
        assert_eq!(moved["linksLeft"], 0);
        wait_until("every page is on the server", || {
            state
                .workspaces
                .find(&shared)
                .and_then(|w| w.meta().status)
                .is_some_and(|s| s.state == folio_sync::State::Synced)
                && server.stored_titles(&shared).len() == PAGES
        });
        let stored: i64 = server
            .state
            .db
            .with(|c| {
                c.query_row(
                    "SELECT COUNT(DISTINCT doc_id) FROM (SELECT doc_id FROM docs WHERE workspace_id = ?1
                     UNION SELECT doc_id FROM doc_updates WHERE workspace_id = ?1)",
                    [&shared],
                    |r| r.get(0),
                )
            })
            .unwrap();
        assert_eq!(stored as usize, PAGES + 1, "each page and the page list");
        let left =
            folio_core::export::load_entries(lock(&local.hub).store(), &state.local_id).unwrap();
        assert!(left.iter().all(|e| e.trashed_at.is_some()));

        let target = state.workspaces.get(&shared).unwrap();
        let there = folio_core::export::load_entries(lock(&target.hub).store(), &shared).unwrap();
        let first = there.iter().find(|e| e.title == "Page 0").unwrap();
        let back = json(
            &window,
            "transfer_pages",
            serde_json::json!({
                "workspaceId": shared,
                "request": { "pages": [first.id], "withInner": false },
                "targetId": state.local_id,
                "parent": null,
                "wrapIn": null,
                "remove": false,
            }),
        );
        assert_eq!(back["pages"], 1);
        assert_eq!(back["linksLeft"], 1);

        json(
            &window,
            "sign_out",
            serde_json::json!({ "accountId": account_id }),
        );
        let id = back["rootIds"][0].as_str().unwrap();
        let doc = lock(&local.hub).store().load(id).unwrap();
        let text = folio_core::extract::page_content(&doc).unwrap().body;
        assert!(
            text.contains("Words 0") && text.contains("Page 1"),
            "{text}"
        );
    }

    #[test]
    fn accounts_can_be_managed_from_the_app() {
        let first = app();
        let window = &first.window;
        let server = live_server();
        let hash = folio_server::accounts::hash_password("correct horse").unwrap();
        let ann = server.user("ann", &hash);
        let bea = server.user("bea", &hash);
        server
            .state
            .db
            .with(|c| folio_server::people::set_admin(c, "ann", true))
            .unwrap();
        let account = json(
            window,
            "sign_in",
            serde_json::json!({ "address": server.url, "username": "ann", "password": "correct horse" }),
        );
        assert_eq!(account["admin"], true);
        let id = account["id"].as_str().unwrap();
        let of = |extra: serde_json::Value| {
            let mut args = serde_json::json!({ "accountId": id });
            args.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            args
        };

        let devices = json(window, "devices", of(serde_json::json!({})));
        assert_eq!(devices[0]["current"], true);
        let people = json(window, "people", of(serde_json::json!({})));
        assert_eq!(people.as_array().unwrap().len(), 2);

        let link = json(
            window,
            "create_reset_link",
            of(serde_json::json!({ "userId": bea })),
        );
        let link = link["url"].as_str().unwrap();
        let details = json(
            window,
            "invite_details",
            serde_json::json!({ "link": link }),
        );
        assert_eq!(details["kind"], "reset");
        assert_eq!(details["user"]["username"], "bea");
        let accepted = json(
            window,
            "accept_invite",
            serde_json::json!({ "link": link, "password": "beas new one" }),
        );
        assert_ne!(accepted["accountId"], id);

        let device = json(window, "create_device_link", of(serde_json::json!({})));
        let other = app();
        let link = device["url"].as_str().unwrap();
        json(
            &other.window,
            "accept_invite",
            serde_json::json!({ "link": link }),
        );
        let there = json(&other.window, "accounts", serde_json::json!({}));
        assert_eq!(there[0]["user"]["username"], "ann");
        assert_eq!(there[0]["admin"], true);

        json(
            window,
            "change_password",
            of(serde_json::json!({ "current": "correct horse", "password": "anns new one" })),
        );
        wait_until("the other device is signed out", || {
            json(&other.window, "accounts", serde_json::json!({}))[0]["status"]["state"]
                == "signed-out"
        });
        let wrong = invoke(
            window,
            "delete_account",
            InvokeBody::Json(of(serde_json::json!({ "password": "correct horse" }))),
            HeaderMap::new(),
        )
        .unwrap_err();
        assert!(wrong.as_str().unwrap().contains("password"), "{wrong}");
        json(
            window,
            "set_admin",
            of(serde_json::json!({ "userId": bea, "admin": true })),
        );
        json(
            window,
            "delete_account",
            of(serde_json::json!({ "password": "anns new one" })),
        );
        let left = json(window, "accounts", serde_json::json!({}));
        assert!(left.as_array().unwrap().iter().all(|a| a["id"] != id));
        let gone = server
            .state
            .db
            .with(|c| folio_server::accounts::get_user(c, &ann))
            .unwrap();
        assert!(gone.is_none());
    }

    fn app_with_updater(updater: serde_json::Value) -> App<MockRuntime> {
        let mut context = mock_context(noop_assets());
        context
            .config_mut()
            .plugins
            .0
            .insert("updater".into(), updater);
        mock_builder()
            .plugin(tauri_plugin_updater::Builder::new().build())
            .build(context)
            .unwrap()
    }

    #[test]
    fn updates_stay_off_unless_a_release_build_fills_in_the_key_and_endpoint() {
        let shipped: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let app = app_with_updater(shipped["plugins"]["updater"].clone());
        assert!(!updates::configured(app.handle()));

        let release = app_with_updater(serde_json::json!({
            "pubkey": "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkK",
            "endpoints": ["https://example.com/releases/latest/download/latest.json"],
            "requireSignedVersion": true,
        }));
        assert!(updates::configured(release.handle()));
    }

    #[test]
    fn a_damaged_database_is_repaired_at_startup_and_reported_once() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("folio.db"), b"not a database at all").unwrap();
        std::fs::write(dir.path().join("accounts.json"), b"{ not json").unwrap();

        let state =
            AppState::open(dir.path(), Arc::new(accounts::MemoryTokens::default())).unwrap();
        let notices = std::mem::take(&mut *state.notices.lock().unwrap());
        assert_eq!(notices.len(), 2, "{notices:?}");
        assert!(
            notices[0]
                .starts_with("Folio found damage in the saved copy of “My Notes” and repaired it.")
        );
        assert!(notices[0].contains("folio.db.damaged-"));
        assert!(notices[1].starts_with("Folio couldn't read its list of servers and accounts"));
        assert!(state.notices.lock().unwrap().is_empty());
        drop(state);

        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().any(|n| n.starts_with("folio.db.damaged-")),
            "{names:?}"
        );
        assert!(
            names
                .iter()
                .any(|n| n.starts_with("accounts.json.damaged-")),
            "{names:?}"
        );
        let state =
            AppState::open(dir.path(), Arc::new(accounts::MemoryTokens::default())).unwrap();
        assert!(state.notices.lock().unwrap().is_empty());
    }
}
