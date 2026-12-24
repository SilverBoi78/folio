use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use folio_core::export::{self, Format};
use folio_core::hub::{DEFAULT_IDLE_COMPACTION, DEFAULT_INDEX_DELAY, WORK_BUDGET, lock};
use folio_core::{AttachmentStore, DocHub, Query, Run, import, transfer};
use folio_protocol::api::{Me, Role};
use folio_sync::{Client, Engine, Event, Host, SharedHub, State, Status, Target};
use serde::Deserialize;
use serde_json::{Value, json as value};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;
use wasmtimer::tokio::sleep;
use web_time::Instant;

use crate::storage::Storage;
use crate::{Answer, args, fail, json};

const TICK: Duration = Duration::from_millis(250);
const BUSY_TICK: Duration = Duration::from_millis(10);
const SMALL_BUDGET: Duration = Duration::from_millis(20);
const DEFAULT_SEARCH_LIMIT: usize = 30;
const MAX_SEARCH_LIMIT: usize = 200;
const READ_ONLY: &str = "You can only view this workspace.";
const GONE: &str = "that workspace isn't on this device anymore";

struct Space {
    name: String,
    role: Role,
    hub: SharedHub,
    status: Option<Status>,
    index_changed: bool,
}

type Sent = (Value, Option<Vec<u8>>);

pub struct Inner {
    storage: Storage,
    images: Arc<AttachmentStore>,
    spaces: RefCell<HashMap<String, Space>>,
    engine: RefCell<Option<Engine>>,
    events: UnboundedSender<Sent>,
    running: Cell<bool>,
}

struct BrowserHost(Weak<Inner>);

impl Host for BrowserHost {
    fn workspaces(&self, me: &Me) -> Vec<Target> {
        self.0
            .upgrade()
            .map(|inner| inner.reconcile(me))
            .unwrap_or_default()
    }

    fn event(&self, event: Event) {
        let Some(inner) = self.0.upgrade() else {
            return;
        };
        match event {
            Event::Account(status) => {
                inner.tell(value!({ "type": "account", "status": status }), None);
            }
            Event::Workspace { workspace, status } => {
                if let Some(space) = inner.spaces.borrow_mut().get_mut(&workspace) {
                    space.status = Some(status.clone());
                }
                inner.tell(
                    value!({ "type": "status", "workspace": workspace, "status": status }),
                    None,
                );
            }
            Event::Presence {
                workspace,
                doc,
                update,
            } => inner.tell(
                value!({ "type": "presence", "workspace": workspace, "doc": doc }),
                Some(update),
            ),
            Event::AttachmentReady { id } => {
                inner.tell(value!({ "type": "image", "id": id }), None);
            }
            Event::Problem { workspace, message } => inner.tell(
                value!({ "type": "problem", "workspace": workspace, "message": message }),
                None,
            ),
            Event::Me(me) => {
                let count = me.workspaces.len();
                inner.tell(value!({ "type": "me", "me": me }), None);
                spawn_local(async move {
                    let _ = inner.storage.make_room(count).await;
                });
            }
        }
    }

    fn attachments(&self) -> Arc<AttachmentStore> {
        match self.0.upgrade() {
            Some(inner) => inner.images.clone(),
            None => Arc::new(
                Storage::images_in_memory().expect("an empty in-memory database always opens"),
            ),
        }
    }

    fn keeps_images(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|inner| inner.storage.is_kept())
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Body {
    workspace: String,
    doc: String,
    subscriber: Option<String>,
    query: Value,
    limit: Option<usize>,
    format: String,
    files: Vec<PickedFile>,
    wrap_in: Option<String>,
    pages: Option<Vec<String>>,
    with_inner: bool,
    target: String,
    parent: Option<String>,
    remove: bool,
}

#[derive(Deserialize)]
struct PickedFile {
    path: String,
    size: usize,
    modified: Option<i64>,
}

impl Inner {
    pub async fn start(
        origin: &str,
        folder: Option<&str>,
        me: Option<Me>,
        on_event: js_sys::Function,
    ) -> Result<Rc<Self>, JsValue> {
        let client = Client::new(origin).map_err(fail)?;
        let me = match (me, client.me().await) {
            (_, Ok(fresh)) => fresh,
            (Some(known), Err(e)) if !e.is_unauthorized() => known,
            (_, Err(e)) => return Err(fail(e)),
        };
        let storage = Storage::open(folder).await?;
        storage.make_room(me.workspaces.len()).await?;
        let (events, mut waiting) = unbounded_channel::<Sent>();
        let inner = Rc::new(Self {
            images: Arc::new(storage.images().map_err(fail)?),
            storage,
            spaces: RefCell::default(),
            engine: RefCell::default(),
            events,
            running: Cell::new(true),
        });
        spawn_local(async move {
            while let Some((event, bytes)) = waiting.recv().await {
                let bytes = bytes.map_or(JsValue::UNDEFINED, |b| {
                    js_sys::Uint8Array::from(b.as_slice()).into()
                });
                let _ = on_event.call2(
                    &JsValue::NULL,
                    &JsValue::from_str(&event.to_string()),
                    &bytes,
                );
            }
        });
        inner.reconcile(&me);
        inner.tell(value!({ "type": "me", "me": me }), None);
        let host = Arc::new(BrowserHost(Rc::downgrade(&inner)));
        *inner.engine.borrow_mut() = Some(Engine::start(client, host));
        spawn_local(work_in_background(Rc::downgrade(&inner)));
        Ok(inner)
    }

    pub fn stop(&self) {
        self.running.set(false);
        if let Some(engine) = self.engine.borrow_mut().take() {
            engine.stop();
        }
        for space in self.spaces.borrow().values() {
            lock(&space.hub).compact_all();
        }
        self.spaces.borrow_mut().clear();
    }

    fn tell(&self, event: Value, bytes: Option<Vec<u8>>) {
        let _ = self.events.send((event, bytes));
    }

    fn reconcile(&self, me: &Me) -> Vec<Target> {
        let mut spaces = self.spaces.borrow_mut();
        let gone: Vec<String> = spaces
            .keys()
            .filter(|id| !me.workspaces.iter().any(|w| &w.id == *id))
            .cloned()
            .collect();
        for id in gone {
            spaces.remove(&id);
            self.storage.forget(&id);
        }
        let mut targets = Vec::new();
        for summary in &me.workspaces {
            if !spaces.contains_key(&summary.id) {
                let store = match self.storage.workspace(&summary.id) {
                    Ok(store) => store,
                    Err(e) => {
                        let message = format!("“{}” couldn't be opened: {e}", summary.name);
                        self.tell(
                            value!({ "type": "problem", "workspace": summary.id, "message": message }),
                            None,
                        );
                        continue;
                    }
                };
                spaces.insert(
                    summary.id.clone(),
                    Space {
                        name: summary.name.clone(),
                        role: summary.role,
                        hub: Arc::new(Mutex::new(DocHub::new(store))),
                        status: None,
                        index_changed: false,
                    },
                );
            }
            let Some(space) = spaces.get_mut(&summary.id) else {
                continue;
            };
            space.name = summary.name.clone();
            space.role = summary.role;
            targets.push(Target {
                workspace: summary.id.clone(),
                role: summary.role,
                hub: space.hub.clone(),
            });
        }
        targets
    }

    fn is_downloading(&self) -> bool {
        self.spaces.borrow().values().any(|space| {
            space
                .status
                .as_ref()
                .is_some_and(|status| status.state == State::Syncing)
        })
    }

    fn hub(&self, workspace: &str) -> Result<SharedHub, JsValue> {
        self.spaces
            .borrow()
            .get(workspace)
            .map(|space| space.hub.clone())
            .ok_or_else(|| fail(GONE))
    }

    fn writable(&self, workspace: &str) -> Result<SharedHub, JsValue> {
        let role = self.spaces.borrow().get(workspace).map(|s| s.role);
        match role {
            Some(role) if role.can_edit() => self.hub(workspace),
            Some(_) => Err(fail(READ_ONLY)),
            None => Err(fail(GONE)),
        }
    }

    fn indexed(&self, workspace: &str) -> Result<SharedHub, JsValue> {
        let hub = self.hub(workspace)?;
        let run = lock(&hub).index_recent(WORK_BUDGET);
        self.report_index(workspace, &run);
        Ok(hub)
    }

    fn report_index(&self, workspace: &str, run: &Run) {
        let mut spaces = self.spaces.borrow_mut();
        let Some(space) = spaces.get_mut(workspace) else {
            return;
        };
        space.index_changed |= run.done > 0;
        if run.remaining == 0 && std::mem::take(&mut space.index_changed) {
            self.tell(value!({ "type": "index", "workspace": workspace }), None);
        }
    }

    pub fn call(&self, method: &str, body: &str, bytes: Option<Vec<u8>>) -> Answer {
        let b: Body = args(body)?;
        let ws = b.workspace.as_str();
        let engine = || self.engine.borrow().clone();
        match method {
            "workspaces" => {
                let spaces = self.spaces.borrow();
                let list: Vec<Value> = spaces
                    .iter()
                    .map(|(id, s)| {
                        value!({ "id": id, "name": s.name, "role": s.role, "status": s.status })
                    })
                    .collect();
                json(&list)
            }
            "loadDoc" => {
                let hub = self.hub(ws)?;
                let state = lock(&hub).store().encode_state(&b.doc);
                raw(state)
            }
            "openDoc" => {
                let subscriber = b.subscriber.unwrap_or_default();
                let events = self.events.clone();
                let about = value!({
                    "type": "doc", "workspace": ws, "doc": b.doc, "subscriber": subscriber,
                });
                let listener = Box::new(move |update: &[u8]| {
                    events.send((about.clone(), Some(update.to_vec()))).is_ok()
                });
                let hub = self.hub(ws)?;
                let state = lock(&hub).open(&b.doc, &subscriber, listener);
                raw(state)
            }
            "closeDoc" => {
                if let Ok(hub) = self.hub(ws) {
                    lock(&hub).close(&b.doc, &b.subscriber.unwrap_or_default());
                }
                Ok(JsValue::NULL)
            }
            "applyUpdate" => {
                let hub = self.writable(ws)?;
                let update = bytes.unwrap_or_default();
                nothing(lock(&hub).apply_update(&b.doc, &update, b.subscriber.as_deref()))
            }
            "deleteDoc" => {
                let hub = self.writable(ws)?;
                nothing(lock(&hub).delete(&b.doc))
            }
            "putAttachment" => {
                self.writable(ws)?;
                let kept = self.images.put(&bytes.unwrap_or_default()).map_err(fail)?;
                json(&value!({ "id": kept.id, "mime": kept.mime, "size": kept.size }))
            }
            "image" => match self.images.get(&b.doc).map_err(fail)? {
                Some((bytes, _)) => Ok(js_sys::Uint8Array::from(bytes.as_slice()).into()),
                None => Ok(JsValue::NULL),
            },
            "search" => {
                let limit = b
                    .limit
                    .unwrap_or(DEFAULT_SEARCH_LIMIT)
                    .min(MAX_SEARCH_LIMIT);
                let text = b.query.as_str().unwrap_or_default();
                let hub = self.indexed(ws)?;
                let hits = lock(&hub).store().search(text, limit).map_err(fail)?;
                json(&hits)
            }
            "backlinks" => {
                let hub = self.indexed(ws)?;
                let found = lock(&hub).store().backlinks(&b.doc).map_err(fail)?;
                json(&found)
            }
            "tags" => {
                let hub = self.indexed(ws)?;
                let tags = lock(&hub).store().tags().map_err(fail)?;
                json(&tags)
            }
            "pagesWithTag" => {
                let hub = self.indexed(ws)?;
                let text = b.query.as_str().unwrap_or_default();
                let pages = lock(&hub).store().pages_with_tag(text).map_err(fail)?;
                json(&pages)
            }
            "tasks" => {
                let hub = self.indexed(ws)?;
                let tasks = lock(&hub).store().tasks().map_err(fail)?;
                json(&tasks)
            }
            "queryDatabase" => {
                let query: Query = serde_json::from_value(b.query).map_err(fail)?;
                let hub = self.indexed(ws)?;
                let rows = lock(&hub)
                    .store()
                    .database_rows(&b.doc, &query)
                    .map_err(fail)?;
                json(&rows)
            }
            "pageEditedAt" => {
                let hub = self.hub(ws)?;
                let at = lock(&hub).store().edited_at(&b.doc).map_err(fail)?;
                json(&at)
            }
            "rebuildIndex" => {
                let hub = self.hub(ws)?;
                nothing(lock(&hub).reset_index())
            }
            "exportPage" => {
                let hub = self.hub(ws)?;
                let page = export::single_page(
                    lock(&hub).store(),
                    &self.images,
                    ws,
                    &b.doc,
                    format_of(&b.format),
                )
                .map_err(fail)?;
                if page.images.is_empty() {
                    return file(&page.file_name, page.text.as_bytes(), 1, 0);
                }
                let files = [(page.file_name.clone(), page.text)];
                let (zip, images) =
                    export::zip_bundle(&files, &page.images, &self.images).map_err(fail)?;
                let stem = page.file_name.trim_end_matches(".md");
                file(&format!("{stem}.zip"), &zip, 1, images)
            }
            "exportWorkspace" => {
                let hub = self.hub(ws)?;
                let name = self
                    .spaces
                    .borrow()
                    .get(ws)
                    .map(|s| s.name.clone())
                    .unwrap_or_default();
                let bundle = export::workspace(
                    lock(&hub).store(),
                    &self.images,
                    ws,
                    &name,
                    format_of(&b.format),
                )
                .map_err(fail)?;
                let pages = bundle
                    .files
                    .iter()
                    .filter(|(path, _)| path != "index.html")
                    .count();
                let (zip, images) = export::zip_bundle(&bundle.files, &bundle.images, &self.images)
                    .map_err(fail)?;
                let name = folio_core::layout::sanitize(&name);
                file(&format!("{name}.zip"), &zip, pages, images)
            }
            "importFiles" => {
                let hub = self.writable(ws)?;
                let bytes = bytes.unwrap_or_default();
                let mut picked = import::Uploaded::default();
                let mut at = 0;
                for entry in b.files {
                    let end = (at + entry.size).min(bytes.len());
                    picked.insert(&entry.path, bytes[at..end].to_vec(), entry.modified);
                    at = end;
                }
                let report =
                    import::import_from(&hub, &self.images, ws, &picked, b.wrap_in.as_deref())
                        .map_err(fail)?;
                json(&value!({
                    "pages": report.pages,
                    "images": report.images,
                    "rootId": report.root,
                    "skipped": report.skipped,
                }))
            }
            "checkTransfer" => {
                let hub = self.indexed(ws)?;
                let request = transfer::Request {
                    pages: b.pages.as_deref(),
                    with_inner: b.with_inner,
                    ..transfer::Request::default()
                };
                let place = transfer::Place {
                    hub: &hub,
                    workspace: ws,
                };
                let check = transfer::check(place, &request).map_err(fail)?;
                json(&value!({ "pages": check.pages, "linksLeft": check.links_left }))
            }
            "transferPages" => self.transfer(&b),
            "sendPresence" => {
                if let Some(engine) = engine() {
                    engine.send_presence(ws, &b.doc, bytes.unwrap_or_default());
                }
                Ok(JsValue::NULL)
            }
            "queryPresence" => {
                if let Some(engine) = engine() {
                    engine.query_presence(ws, &b.doc);
                }
                Ok(JsValue::NULL)
            }
            "refresh" => {
                if let Some(engine) = engine() {
                    engine.refresh();
                }
                Ok(JsValue::NULL)
            }
            "reconnect" => {
                if let Some(engine) = engine() {
                    engine.reconnect();
                }
                Ok(JsValue::NULL)
            }
            "unsent" => {
                let spaces = self.spaces.borrow();
                let waiting = spaces
                    .values()
                    .any(|s| s.status.as_ref().is_some_and(|s| s.state != State::Synced));
                json(&waiting)
            }
            other => Err(fail(format!("unknown call {other}"))),
        }
    }

    fn transfer(&self, b: &Body) -> Answer {
        let from = if b.remove {
            self.writable(&b.workspace)?
        } else {
            self.hub(&b.workspace)?
        };
        let to = self.writable(&b.target)?;
        if b.remove && b.workspace == b.target {
            return Err(fail("those pages are already in this workspace"));
        }
        let source = transfer::Place {
            hub: &from,
            workspace: &b.workspace,
        };
        let request = transfer::Request {
            pages: b.pages.as_deref(),
            with_inner: b.with_inner,
            parent: b.parent.as_deref(),
            wrap_in: b.wrap_in.as_deref(),
        };
        let target = transfer::Place {
            hub: &to,
            workspace: &b.target,
        };
        let copied = transfer::copy(source, target, &request).map_err(fail)?;
        if b.remove {
            transfer::trash_originals(source, &copied).map_err(fail)?;
        }
        let missing = copied
            .images
            .iter()
            .filter(|id| !matches!(self.images.mime(id), Ok(Some(_))))
            .count();
        json(&value!({
            "pages": copied.pages,
            "linksLeft": copied.links_left,
            "imagesMissing": missing,
            "rootIds": copied.roots,
        }))
    }
}

async fn work_in_background(inner: Weak<Inner>) {
    let mut busy = false;
    let mut syncing = false;
    loop {
        sleep(if busy && !syncing { BUSY_TICK } else { TICK }).await;
        busy = false;
        let Some(inner) = inner.upgrade().filter(|inner| inner.running.get()) else {
            return;
        };
        let hubs: Vec<(String, SharedHub)> = inner
            .spaces
            .borrow()
            .iter()
            .map(|(id, space)| (id.clone(), space.hub.clone()))
            .collect();
        syncing = inner.is_downloading();
        let budget = if syncing { SMALL_BUDGET } else { WORK_BUDGET };
        for (id, hub) in hubs {
            let now = Instant::now();
            let compacted = lock(&hub).compact_idle(now, DEFAULT_IDLE_COMPACTION, budget);
            let indexed = lock(&hub).index_idle(now, DEFAULT_INDEX_DELAY, budget);
            inner.report_index(&id, &indexed);
            busy |= compacted.remaining > 0 || indexed.remaining > 0;
        }
    }
}

fn format_of(name: &str) -> Format {
    if name == "html" {
        Format::Html
    } else {
        Format::Markdown
    }
}

fn raw(result: folio_core::Result<Vec<u8>>) -> Answer {
    result
        .map(|bytes| js_sys::Uint8Array::from(bytes.as_slice()).into())
        .map_err(fail)
}

fn nothing(result: folio_core::Result<()>) -> Answer {
    result.map(|()| JsValue::NULL).map_err(fail)
}

fn file(name: &str, bytes: &[u8], pages: usize, images: usize) -> Answer {
    let out = js_sys::Array::new();
    out.push(&json(
        &value!({ "name": name, "pages": pages, "images": images }),
    )?);
    out.push(&js_sys::Uint8Array::from(bytes));
    Ok(out.into())
}
