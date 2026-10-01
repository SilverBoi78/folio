mod commands;
mod mirror;

use std::sync::Mutex;
use std::time::{Duration, Instant};

use folio_core::hub::{DEFAULT_IDLE_COMPACTION, DEFAULT_INDEX_DELAY};
use folio_core::{AttachmentStore, DocHub, DocStore, IndexRun};
use mirror::{Mirror, MirrorStatus};
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, Builder, Emitter, Manager, RunEvent, Runtime};

const ATTACHMENT_SCHEME: &str = "attachment";
const INDEX_CHANGED_EVENT: &str = "index-changed";
const MIRROR_STATUS_EVENT: &str = "mirror-status";
pub(crate) const MIRROR_FOLDER_KEY: &str = "mirror_folder";
const TICK: Duration = Duration::from_millis(250);

pub struct AppState {
    pub hub: Mutex<DocHub>,
    pub attachments: AttachmentStore,
    pub mirror: Mutex<Option<Mirror>>,
    pub workspace_id: String,
}

impl AppState {
    fn open(data_dir: &std::path::Path) -> folio_core::Result<Self> {
        Self::with_store(
            DocStore::open(data_dir.join("folio.db"))?,
            AttachmentStore::open(data_dir.join("attachments"))?,
        )
    }

    pub(crate) fn with_store(
        store: DocStore,
        attachments: AttachmentStore,
    ) -> folio_core::Result<Self> {
        let workspace_id = store.local_workspace_id()?;
        let mirror = match store.setting(MIRROR_FOLDER_KEY)?.filter(|f| !f.is_empty()) {
            Some(folder) => match Mirror::open(&folder) {
                Ok(mirror) => Some(mirror),
                Err(e) => {
                    eprintln!("folio: couldn't open the mirror folder {folder}: {e}");
                    None
                }
            },
            None => None,
        };
        Ok(Self {
            hub: Mutex::new(DocHub::new(store)),
            attachments,
            mirror: Mutex::new(mirror),
            workspace_id,
        })
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = with_commands(Builder::default())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            app.manage(AppState::open(&data_dir)?);
            spawn_background(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Folio failed to start");

    app.run(|app, event| {
        if let RunEvent::Exit = event
            && let Some(state) = app.try_state::<AppState>()
        {
            if let Ok(mut hub) = state.hub.lock() {
                log_index_errors(&hub.index_pending());
                if let Err(e) = hub.compact_all() {
                    eprintln!("folio: compaction on exit failed: {e}");
                }
            }
            sync_mirror(app, &state, Instant::now(), true);
        }
    });
}

pub(crate) fn sync_mirror<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    now: Instant,
    force: bool,
) {
    let Ok(mut hub) = state.hub.lock() else {
        return;
    };
    let changed = hub.take_changed();
    let Ok(mut guard) = state.mirror.lock() else {
        return;
    };
    let Some(mirror) = guard.as_mut() else {
        return;
    };
    mirror.note_changes(changed, now);
    if !force && !mirror.is_due(now) {
        return;
    }
    let planned = mirror.plan(hub.store(), &state.attachments, &state.workspace_id);
    drop(hub);
    let result = planned.and_then(|plan| mirror.apply(plan, &state.attachments));
    if let Err(e) = &result {
        eprintln!("folio: updating the Markdown mirror failed: {e}");
        mirror.fail(e);
    }
    let status = mirror.status().clone();
    drop(guard);
    announce_mirror(app, &status);
}

pub(crate) fn announce_mirror<R: Runtime>(app: &AppHandle<R>, status: &MirrorStatus) {
    if let Err(e) = app.emit(MIRROR_STATUS_EVENT, status) {
        eprintln!("folio: couldn't announce the mirror status: {e}");
    }
}

pub(crate) fn report_index_run<R: Runtime>(app: &AppHandle<R>, run: &IndexRun) {
    log_index_errors(run);
    if run.indexed > 0
        && let Err(e) = app.emit(INDEX_CHANGED_EVENT, ())
    {
        eprintln!("folio: couldn't announce index changes: {e}");
    }
}

fn log_index_errors(run: &IndexRun) {
    for (doc_id, e) in &run.errors {
        eprintln!("folio: indexing {doc_id} failed: {e}");
    }
}

fn with_commands<R: Runtime>(builder: Builder<R>) -> Builder<R> {
    builder
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::local_workspace,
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
            commands::choose_mirror_folder,
            commands::stop_mirror,
            commands::open_mirror_folder,
            commands::export_page,
            commands::export_workspace,
            commands::import_folder,
            commands::print_page,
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
        loop {
            std::thread::sleep(TICK);
            let state = app.state::<AppState>();
            let now = Instant::now();
            let run = {
                let Ok(mut hub) = state.hub.lock() else {
                    return;
                };
                if let Err(e) = hub.compact_idle(now, DEFAULT_IDLE_COMPACTION) {
                    eprintln!("folio: compaction failed: {e}");
                }
                hub.index_idle(now, DEFAULT_INDEX_DELAY)
            };
            report_index_run(&app, &run);
            sync_mirror(&app, &state, now, false);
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
                    DocStore::open_in_memory().unwrap(),
                    AttachmentStore::open(dir.path().join("attachments")).unwrap(),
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
        headers: HeaderMap,
    ) -> Result<InvokeResponseBody, serde_json::Value> {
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
    fn local_workspace_is_stable() {
        let TestApp { window, .. } = app();
        let get = || -> serde_json::Value {
            invoke(
                &window,
                "local_workspace",
                InvokeBody::default(),
                HeaderMap::new(),
            )
            .unwrap()
            .deserialize()
            .unwrap()
        };
        let first = get();
        assert!(
            first["id"].as_str().is_some_and(|id| id.len() == 36),
            "{first}"
        );
        assert_eq!(get()["id"], first["id"]);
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
                .contains("invalid document update"),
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
        *state.mirror.lock().unwrap() = Some(Mirror::open(&root).unwrap());
        invoke(
            &window,
            "apply_update",
            InvokeBody::Raw(meta_update(&[(
                "0199a0c4-0000-7000-8000-0000000000a1",
                "Mirrored",
            )])),
            doc_header(&state.workspace_id),
        )
        .unwrap();
        sync_mirror(app.handle(), &state, Instant::now(), true);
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
}
