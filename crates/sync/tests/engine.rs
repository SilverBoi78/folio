use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use folio_core::transfer::{self, Place};
use folio_core::{AttachmentStore, DocHub, DocStore, extract};
use folio_protocol::api::{Me, Role};
use folio_server::{AppState, Config, State as ServerState, accounts, auth, workspaces};
use folio_sync::{Client, Engine, Event, Host, SharedHub, State, Target};
use tempfile::TempDir;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Any, Doc, GetString, Map, MapPrelim, Out, ReadTxn, StateVector, Text, Transact, Update};

const WAIT: Duration = Duration::from_secs(15);

struct Server {
    addr: String,
    state: AppState,
    _dir: TempDir,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl Server {
    async fn start() -> Self {
        Self::start_with(false).await
    }

    async fn start_with(self_signed_tls: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let config = Config {
            listen: addr.clone(),
            self_signed_tls,
            ..Config::default()
        };
        let state = ServerState::open(dir.path(), config).unwrap();
        let mut server = Self {
            addr,
            state,
            _dir: dir,
            stop: None,
            task: None,
        };
        server.serve(listener);
        server
    }

    fn serve(&mut self, listener: TcpListener) {
        let (stop, stopped) = oneshot::channel::<()>();
        let state = self.state.clone();
        self.stop = Some(stop);
        self.task = Some(tokio::spawn(async move {
            folio_server::serve(listener, state, async {
                let _ = stopped.await;
            })
            .await
            .unwrap();
        }));
    }

    async fn pause(&mut self) {
        let _ = self.stop.take().unwrap().send(());
        tokio::time::timeout(WAIT, self.task.take().unwrap())
            .await
            .expect("the server stops")
            .unwrap();
    }

    async fn resume(&mut self) {
        let listener = TcpListener::bind(&self.addr).await.unwrap();
        self.serve(listener);
    }

    fn url(&self) -> String {
        self.state.link("")
    }

    fn user(&self, username: &str) -> (String, String) {
        self.state
            .db
            .with(|c| {
                let user = accounts::insert_user(c, username, username, "unused").unwrap();
                let token = auth::create_session(c, &user.id, None, 86_400_000)?;
                Ok::<_, rusqlite::Error>((user.id, token))
            })
            .unwrap()
    }

    fn workspace(&self, owner: &str, members: &[(&str, Role)]) -> String {
        self.state
            .db
            .with(|c| {
                let id = workspaces::create(c, "Shared", owner)?;
                for (user, role) in members {
                    workspaces::add_member(c, &id, user, *role)?;
                }
                Ok::<_, rusqlite::Error>(id)
            })
            .unwrap()
    }

    fn stored_text(&self, workspace: &str, doc: &str) -> String {
        let key = folio_protocol::DocKey::new(workspace, doc).unwrap();
        let (doc, _) = self
            .state
            .db
            .with(|c| folio_server::docs::load(c, &key))
            .unwrap();
        doc.get_or_insert_text("content")
            .get_string(&doc.transact())
    }
}

#[derive(Default)]
struct Recorded {
    events: Vec<Event>,
    statuses: HashMap<String, State>,
    account: Option<State>,
    me: Option<Me>,
}

struct TestHost {
    hubs: Mutex<HashMap<String, SharedHub>>,
    attachments: Arc<AttachmentStore>,
    recorded: Mutex<Recorded>,
    _dir: TempDir,
}

impl Host for TestHost {
    fn workspaces(&self, me: &Me) -> Vec<Target> {
        let mut hubs = self.hubs.lock().unwrap();
        hubs.retain(|id, _| me.workspaces.iter().any(|w| &w.id == id));
        me.workspaces
            .iter()
            .map(|w| Target {
                workspace: w.id.clone(),
                role: w.role,
                hub: hubs
                    .entry(w.id.clone())
                    .or_insert_with(|| {
                        Arc::new(Mutex::new(DocHub::new(DocStore::open_in_memory().unwrap())))
                    })
                    .clone(),
            })
            .collect()
    }

    fn event(&self, event: Event) {
        let mut recorded = self.recorded.lock().unwrap();
        match &event {
            Event::Workspace { workspace, status } => {
                recorded.statuses.insert(workspace.clone(), status.state);
            }
            Event::Account(status) => recorded.account = Some(status.state),
            Event::Me(me) => recorded.me = Some(me.clone()),
            _ => {}
        }
        recorded.events.push(event);
    }

    fn attachments(&self) -> Arc<AttachmentStore> {
        self.attachments.clone()
    }
}

struct Relay {
    addr: String,
    frozen: tokio::sync::watch::Sender<bool>,
}

impl Relay {
    async fn to(server: &Server) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let (frozen, freeze) = tokio::sync::watch::channel(false);
        let target = server.addr.clone();
        tokio::spawn(async move {
            while let Ok((near, _)) = listener.accept().await {
                let far = tokio::net::TcpStream::connect(&target).await.unwrap();
                let (near_in, near_out) = near.into_split();
                let (far_in, far_out) = far.into_split();
                let old = *freeze.borrow();
                tokio::spawn(pass_on(near_in, far_out, freeze.clone(), old));
                tokio::spawn(pass_on(far_in, near_out, freeze.clone(), old));
            }
        });
        Self { addr, frozen }
    }
}

async fn pass_on(
    mut from: tokio::net::tcp::OwnedReadHalf,
    mut to: tokio::net::tcp::OwnedWriteHalf,
    mut freeze: tokio::sync::watch::Receiver<bool>,
    unaffected: bool,
) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buffer = vec![0; 16 * 1024];
    loop {
        tokio::select! {
            changed = freeze.changed(), if !unaffected => {
                if changed.is_ok() && *freeze.borrow() {
                    std::future::pending::<()>().await;
                }
                return;
            }
            read = from.read(&mut buffer) => match read {
                Ok(n) if n > 0 => {
                    if to.write_all(&buffer[..n]).await.is_err() {
                        return;
                    }
                }
                _ => return,
            },
        }
    }
}

struct Device {
    host: Arc<TestHost>,
    engine: Engine,
    editors: Mutex<HashMap<(String, String), Doc>>,
}

impl Device {
    fn connect(server: &Server, token: &str) -> Self {
        Self::connect_to(&server.url(), token)
    }

    fn connect_to(url: &str, token: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let host = Arc::new(TestHost {
            hubs: Mutex::new(HashMap::new()),
            attachments: Arc::new(AttachmentStore::open(dir.path()).unwrap()),
            recorded: Mutex::new(Recorded::default()),
            _dir: dir,
        });
        let client = Client::new(url).unwrap().with_token(token);
        let engine = Engine::start(client, host.clone());
        Self {
            host,
            engine,
            editors: Mutex::new(HashMap::new()),
        }
    }

    fn reconnect(&mut self, server: &Server, token: &str) {
        self.engine.stop();
        let client = Client::new(&server.url()).unwrap().with_token(token);
        self.engine = Engine::start(client, self.host.clone());
    }

    fn hub(&self, workspace: &str) -> Option<SharedHub> {
        self.host.hubs.lock().unwrap().get(workspace).cloned()
    }

    async fn wait_for_workspace(&self, workspace: &str) -> SharedHub {
        let found = eventually(|| self.hub(workspace)).await;
        found.expect("the workspace arrives")
    }

    fn status(&self, workspace: &str) -> Option<State> {
        self.host
            .recorded
            .lock()
            .unwrap()
            .statuses
            .get(workspace)
            .copied()
    }

    fn account(&self) -> Option<State> {
        self.host.recorded.lock().unwrap().account
    }

    fn edit(&self, workspace: &str, doc: &str, f: impl FnOnce(&Doc)) {
        let hub = self.hub(workspace).unwrap();
        let mut editors = self.editors.lock().unwrap();
        let editor = editors
            .entry((workspace.to_owned(), doc.to_owned()))
            .or_insert_with(|| {
                let editor = Doc::new();
                let state = hub.lock().unwrap().store().encode_state(doc).unwrap();
                editor
                    .transact_mut()
                    .apply_update(Update::decode_v1(&state).unwrap())
                    .unwrap();
                editor
            });
        let state = hub.lock().unwrap().store().encode_state(doc).unwrap();
        editor
            .transact_mut()
            .apply_update(Update::decode_v1(&state).unwrap())
            .unwrap();
        let before = editor.transact().state_vector();
        f(editor);
        let update = editor.transact().encode_state_as_update_v1(&before);
        hub.lock()
            .unwrap()
            .apply_update(doc, &update, Some("editor"))
            .unwrap();
    }

    fn type_text(&self, workspace: &str, doc: &str, at: Option<u32>, s: &str) {
        self.edit(workspace, doc, |editor| {
            let text = editor.get_or_insert_text("content");
            let mut txn = editor.transact_mut();
            let at = at.unwrap_or_else(|| text.len(&txn));
            text.insert(&mut txn, at, s);
        });
    }

    fn text(&self, workspace: &str, doc: &str) -> String {
        let Some(hub) = self.hub(workspace) else {
            return String::new();
        };
        let state = hub.lock().unwrap().store().encode_state(doc).unwrap();
        text_of(&state)
    }

    fn add_page(&self, workspace: &str, id: &str, title: &str, parent: Option<&str>) {
        self.edit(workspace, workspace, |meta| {
            let pages = meta.get_or_insert_map("pages");
            let mut txn = meta.transact_mut();
            pages.insert(
                &mut txn,
                id,
                MapPrelim::from([
                    ("title".to_owned(), Any::from(title)),
                    ("parentId".to_owned(), parent.map_or(Any::Null, Any::from)),
                    ("order".to_owned(), Any::from("a0")),
                    ("kind".to_owned(), Any::from("page")),
                    ("createdAt".to_owned(), Any::from(1.0)),
                    ("trashedAt".to_owned(), Any::Null),
                ]),
            );
        });
    }

    fn set_page(&self, workspace: &str, id: &str, key: &str, value: Any) {
        self.edit(workspace, workspace, |meta| {
            let pages = meta.get_or_insert_map("pages");
            let mut txn = meta.transact_mut();
            let Some(Out::YMap(entry)) = pages.get(&txn, id) else {
                panic!("no page {id}");
            };
            entry.insert(&mut txn, key, value);
        });
    }

    fn remove_page(&self, workspace: &str, id: &str) {
        self.edit(workspace, workspace, |meta| {
            let pages = meta.get_or_insert_map("pages");
            pages.remove(&mut meta.transact_mut(), id);
        });
        self.hub(workspace)
            .unwrap()
            .lock()
            .unwrap()
            .delete(id)
            .unwrap();
    }

    fn tree(&self, workspace: &str) -> Vec<(String, String, Option<String>)> {
        let Some(hub) = self.hub(workspace) else {
            return Vec::new();
        };
        let meta = hub.lock().unwrap().store().load(workspace).unwrap();
        extract::page_entries(&meta)
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.id, e.title, e.parent_id))
            .collect()
    }

    fn presence(&self) -> Vec<(String, Vec<u8>)> {
        self.host
            .recorded
            .lock()
            .unwrap()
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Presence { doc, update, .. } => Some((doc.clone(), update.clone())),
                _ => None,
            })
            .collect()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.engine.stop();
    }
}

fn text_of(state: &[u8]) -> String {
    let doc = Doc::new();
    doc.transact_mut()
        .apply_update(Update::decode_v1(state).unwrap())
        .unwrap();
    doc.get_or_insert_text("content")
        .get_string(&doc.transact())
}

async fn eventually<T>(mut check: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + WAIT;
    loop {
        if let Some(found) = check() {
            return Some(found);
        }
        if Instant::now() > deadline {
            return None;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

async fn until(what: &str, mut check: impl FnMut() -> bool) {
    assert!(
        eventually(|| check().then_some(())).await.is_some(),
        "timed out waiting until {what}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_typing_reaches_the_other_device_in_well_under_200ms() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let a = Device::connect(&server, &ann_token);
    let b = Device::connect(&server, &bob_token);
    a.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&ws).await;
    until("both are synced", || {
        a.status(&ws) == Some(State::Synced) && b.status(&ws) == Some(State::Synced)
    })
    .await;

    a.add_page(&ws, "page-1", "Plans", None);
    a.type_text(&ws, "page-1", None, "Hello");
    until("bob sees the new page and its text", || {
        b.text(&ws, "page-1") == "Hello"
    })
    .await;
    assert_eq!(b.tree(&ws)[0].1, "Plans");

    let mut worst = Duration::ZERO;
    for (i, c) in " from Ann".char_indices() {
        let started = Instant::now();
        a.type_text(&ws, "page-1", None, &c.to_string());
        let want = format!("Hello{}", &" from Ann"[..=i]);
        until("bob sees the keystroke", || b.text(&ws, "page-1") == want).await;
        worst = worst.max(started.elapsed());
    }
    assert!(
        worst < Duration::from_millis(200),
        "slowest keystroke took {worst:?}"
    );

    b.type_text(&ws, "page-1", Some(0), "Bob: ");
    until("ann sees bob's edit", || {
        a.text(&ws, "page-1") == "Bob: Hello from Ann"
    })
    .await;
    until("the server stored everything and acked it", || {
        a.status(&ws) == Some(State::Synced) && b.status(&ws) == Some(State::Synced)
    })
    .await;
    assert_eq!(server.stored_text(&ws, "page-1"), "Bob: Hello from Ann");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn offline_edits_to_the_same_page_and_tree_converge_on_reconnect() {
    let mut server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let a = Device::connect(&server, &ann_token);
    let b = Device::connect(&server, &bob_token);
    a.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&ws).await;

    a.add_page(&ws, "x", "X", None);
    a.add_page(&ws, "y", "Y", None);
    a.type_text(&ws, "x", None, "shared line");
    until("bob has the starting point", || {
        b.text(&ws, "x") == "shared line" && b.tree(&ws).len() == 2
    })
    .await;

    server.pause().await;
    until("both notice they are offline", || {
        a.status(&ws) == Some(State::Offline) && b.status(&ws) == Some(State::Offline)
    })
    .await;

    a.type_text(&ws, "x", Some(0), "A> ");
    a.type_text(&ws, "x", None, " <A");
    a.set_page(&ws, "x", "parentId", Any::from("y"));
    a.set_page(&ws, "y", "title", Any::from("Y by Ann"));
    a.add_page(&ws, "a-new", "Ann's offline page", Some("x"));
    a.type_text(&ws, "a-new", None, "written on a plane");

    b.type_text(&ws, "x", Some(6), "[B]");
    b.set_page(&ws, "y", "parentId", Any::from("x"));
    b.set_page(&ws, "x", "icon", Any::from("🌲"));
    b.add_page(&ws, "b-new", "Bob's offline page", None);
    b.type_text(&ws, "b-new", None, "written on a train");

    server.resume().await;
    a.engine.reconnect();
    b.engine.reconnect();

    until("both have every page", || {
        a.tree(&ws).len() == 4 && b.tree(&ws).len() == 4
    })
    .await;
    until("the page text converges", || {
        let (ta, tb) = (a.text(&ws, "x"), b.text(&ws, "x"));
        ta == tb && ta.contains("A> ") && ta.contains(" <A") && ta.contains("[B]")
    })
    .await;
    until("the new pages arrive", || {
        a.text(&ws, "b-new") == "written on a train" && b.text(&ws, "a-new") == "written on a plane"
    })
    .await;
    until("both are synced", || {
        a.status(&ws) == Some(State::Synced) && b.status(&ws) == Some(State::Synced)
    })
    .await;

    let text = a.text(&ws, "x");
    assert_eq!(
        text.replace("A> ", "")
            .replace(" <A", "")
            .replace("[B]", ""),
        "shared line"
    );
    assert_eq!(a.tree(&ws), b.tree(&ws));
    let tree = a.tree(&ws);
    let parent = |id: &str| tree.iter().find(|t| t.0 == id).unwrap().2.clone();
    assert_eq!(parent("x"), None, "the loop is broken at the smallest id");
    assert_eq!(parent("y").as_deref(), Some("x"));
    assert_eq!(tree.iter().find(|t| t.0 == "y").unwrap().1, "Y by Ann");
    assert_eq!(server.stored_text(&ws, "x"), text);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn edits_made_before_the_app_starts_upload_when_it_connects() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let ws = server.workspace(&ann, &[]);
    let mut a = Device::connect(&server, &ann_token);
    a.wait_for_workspace(&ws).await;
    until("synced", || a.status(&ws) == Some(State::Synced)).await;
    a.engine.stop();
    tokio::time::sleep(Duration::from_millis(50)).await;

    a.add_page(&ws, "p", "Written while closed", None);
    a.type_text(&ws, "p", None, "kept on this device");
    a.reconnect(&server, &ann_token);
    until("the server has the page", || {
        server.stored_text(&ws, "p") == "kept on this device"
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn moving_notes_to_a_server_survives_being_cut_off_halfway() {
    const PAGES: usize = 1_500;
    let mut server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let ws = server.workspace(&ann, &[]);
    let mut a = Device::connect(&server, &ann_token);
    let shared = a.wait_for_workspace(&ws).await;

    let notes = Mutex::new(DocHub::new(DocStore::open_in_memory().unwrap()));
    let meta = Doc::new();
    let pages = meta.get_or_insert_map("pages");
    for n in 0..PAGES {
        let id = format!("note-{n}");
        pages.insert(
            &mut meta.transact_mut(),
            id.as_str(),
            MapPrelim::from([
                ("title", Any::from(format!("Note {n}"))),
                ("order", Any::from("a0")),
                ("kind", Any::from("page")),
            ]),
        );
        let doc = Doc::new();
        let text = doc.get_or_insert_text("content");
        text.insert(&mut doc.transact_mut(), 0, &format!("words {n}"));
        let update = doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        notes
            .lock()
            .unwrap()
            .apply_update(&id, &update, None)
            .unwrap();
    }
    let update = meta
        .transact()
        .encode_state_as_update_v1(&StateVector::default());
    notes
        .lock()
        .unwrap()
        .apply_update("mine", &update, None)
        .unwrap();

    let from = Place {
        hub: &notes,
        workspace: "mine",
    };
    let to = Place {
        hub: &shared,
        workspace: &ws,
    };
    let copied = transfer::copy(from, to, &transfer::Request::default()).unwrap();
    assert_eq!(copied.pages, PAGES);
    transfer::trash_originals(from, &copied).unwrap();

    let stored = |server: &Server| -> usize {
        server
            .state
            .db
            .with(|c| {
                c.query_row(
                    "SELECT COUNT(*) FROM (SELECT doc_id FROM docs WHERE workspace_id = ?1
                     UNION SELECT doc_id FROM doc_updates WHERE workspace_id = ?1)",
                    [&ws],
                    |r| r.get::<_, i64>(0),
                )
            })
            .unwrap() as usize
    };
    until("some pages have arrived", || stored(&server) > 20).await;
    server.pause().await;
    let halfway = stored(&server);
    assert!(halfway < PAGES, "the upload was still going: {halfway}");
    a.engine.stop();
    server.resume().await;
    a.reconnect(&server, &ann_token);
    until("the rest arrives", || {
        stored(&server) == PAGES + 1 && a.status(&ws) == Some(State::Synced)
    })
    .await;

    let b = Device::connect(&server, &ann_token);
    b.wait_for_workspace(&ws).await;
    until("another device has every page once", || {
        let tree = b.tree(&ws);
        tree.len() == PAGES
            && tree
                .iter()
                .all(|(id, title, _)| b.text(&ws, id) == title.replace("Note", "words"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn viewers_follow_along_but_never_send_edits() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (vic, vic_token) = server.user("vic");
    let ws = server.workspace(&ann, &[(&vic, Role::Viewer)]);
    let a = Device::connect(&server, &ann_token);
    let v = Device::connect(&server, &vic_token);
    a.wait_for_workspace(&ws).await;
    v.wait_for_workspace(&ws).await;

    a.add_page(&ws, "p", "Read me", None);
    a.type_text(&ws, "p", None, "from the owner");
    until("the viewer reads it", || {
        v.text(&ws, "p") == "from the owner"
    })
    .await;

    v.type_text(&ws, "p", None, " plus graffiti");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(server.stored_text(&ws, "p"), "from the owner");
    assert_eq!(a.text(&ws, "p"), "from the owner");
    assert_eq!(v.status(&ws), Some(State::Synced));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn images_upload_from_one_device_and_download_on_the_other() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let a = Device::connect(&server, &ann_token);
    let b = Device::connect(&server, &bob_token);
    a.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&ws).await;

    let png = b"\x89PNG\r\n\x1a\nnot really an image".to_vec();
    let stored = a.host.attachments.put(&png).unwrap();
    a.add_page(&ws, "pic", "Photo", None);
    a.edit(&ws, "pic", |doc| {
        let root = doc.get_or_insert_xml_fragment("content");
        let mut txn = doc.transact_mut();
        let img =
            yrs::XmlFragment::push_back(&root, &mut txn, yrs::XmlElementPrelim::empty("image"));
        yrs::Xml::insert_attribute(&img, &mut txn, "attachment", stored.id.as_str());
    });

    until("bob has the image", || {
        b.host.attachments.get(&stored.id).ok().flatten().is_some()
    })
    .await;
    until("bob is told it arrived", || {
        b.host
            .recorded
            .lock()
            .unwrap()
            .events
            .iter()
            .any(|e| matches!(e, Event::AttachmentReady { id } if *id == stored.id))
    })
    .await;
    until("ann is synced", || a.status(&ws) == Some(State::Synced)).await;
    let hub = a.hub(&ws).unwrap();
    assert!(
        hub.lock()
            .unwrap()
            .store()
            .attachment_synced(&stored.id)
            .unwrap()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn presence_is_relayed_between_devices() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let a = Device::connect(&server, &ann_token);
    let b = Device::connect(&server, &bob_token);
    a.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&ws).await;
    until("both are synced", || {
        a.status(&ws) == Some(State::Synced) && b.status(&ws) == Some(State::Synced)
    })
    .await;

    let awareness = folio_protocol::AwarenessUpdate {
        clients: HashMap::from([(
            yrs::block::ClientID::new(77),
            yrs::sync::awareness::AwarenessUpdateEntry {
                clock: 1,
                json: Arc::from(r#"{"user":{"name":"Ann"}}"#),
            },
        )]),
    };
    a.engine.send_presence(&ws, &ws, awareness.encode_v1());
    until("bob sees ann", || {
        b.presence()
            .iter()
            .any(|(doc, update)| doc == &ws && String::from_utf8_lossy(update).contains("Ann"))
    })
    .await;

    a.engine.query_presence(&ws, &ws);
    until("asking returns the room's presence", || {
        a.presence()
            .iter()
            .any(|(doc, update)| doc == &ws && String::from_utf8_lossy(update).contains("Ann"))
    })
    .await;
    b.engine.query_presence(&ws, &ws);
    until("bob can ask again", || {
        b.presence().iter().filter(|(doc, _)| doc == &ws).count() >= 2
    })
    .await;

    drop(a);
    until("ann's cursor is removed when she leaves", || {
        b.presence()
            .last()
            .is_some_and(|(_, update)| String::from_utf8_lossy(update).contains("null"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pages_deleted_elsewhere_are_removed_here() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let a = Device::connect(&server, &ann_token);
    let b = Device::connect(&server, &bob_token);
    a.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&ws).await;

    a.add_page(&ws, "gone", "Doomed", None);
    a.type_text(&ws, "gone", None, "bye");
    until("bob has it", || b.text(&ws, "gone") == "bye").await;
    a.remove_page(&ws, "gone");
    until("bob's copy is deleted", || {
        let hub = b.hub(&ws).unwrap();
        let exists = hub.lock().unwrap().store().exists("gone").unwrap();
        !exists && b.tree(&ws).is_empty()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn removed_members_and_ended_sessions_are_reported() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let other = server.workspace(&bob, &[]);
    let b = Device::connect(&server, &bob_token);
    b.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&other).await;
    until("synced", || b.status(&ws) == Some(State::Synced)).await;

    let owner = Client::new(&server.url()).unwrap().with_token(ann_token);
    owner.remove_member(&ws, &bob).await.unwrap();
    until("bob's device drops the workspace", || b.hub(&ws).is_none()).await;
    let me = b.host.recorded.lock().unwrap().me.clone().unwrap();
    assert_eq!(me.workspaces.len(), 1);
    assert_eq!(b.status(&other), Some(State::Synced));

    Client::new(&server.url())
        .unwrap()
        .with_token(bob_token)
        .logout()
        .await
        .unwrap();
    until("bob's device knows it is signed out", || {
        b.account() == Some(State::SignedOut)
    })
    .await;
    assert_eq!(b.status(&other), Some(State::SignedOut));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn workspaces_created_elsewhere_appear_on_refresh() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    let a = Device::connect(&server, &ann_token);
    until("connected", || a.account() == Some(State::Synced)).await;
    assert!(a.host.hubs.lock().unwrap().is_empty());

    let client = Client::new(&server.url()).unwrap().with_token(&ann_token);
    let created = client.create_workspace("Trip").await.unwrap();
    assert_eq!(created.role, Role::Owner);
    a.engine.refresh();
    a.wait_for_workspace(&created.id).await;
    until("synced", || a.status(&created.id) == Some(State::Synced)).await;
    let _ = ann;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_workspace_made_while_connecting_is_not_forgotten() {
    let server = Server::start().await;
    let (ann, ann_token) = server.user("ann");
    for _ in 0..20 {
        let a = Device::connect(&server, &ann_token);
        tokio::time::sleep(Duration::from_millis(1)).await;
        let ws = server.workspace(&ann, &[]);
        a.engine.refresh();
        a.wait_for_workspace(&ws).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_died_while_the_device_slept_is_noticed_on_waking() {
    let server = Server::start().await;
    let (ann, token) = server.user("ann");
    let ws = server.workspace(&ann, &[]);
    let relay = Relay::to(&server).await;
    let phone = Device::connect_to(&format!("http://{}", relay.addr), &token);
    phone.wait_for_workspace(&ws).await;
    until("synced", || phone.status(&ws) == Some(State::Synced)).await;

    phone.engine.reconnect();
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert_eq!(
        phone.account(),
        Some(State::Synced),
        "a good connection stays"
    );

    relay.frozen.send(true).unwrap();
    phone.add_page(&ws, "written-asleep", "Written asleep", None);
    phone.engine.reconnect();
    let woke = Instant::now();
    until("the edit arrives over a new connection", || {
        let (meta, _) = server
            .state
            .db
            .with(|c| folio_server::docs::load(c, &folio_protocol::DocKey::new(&ws, &ws).unwrap()))
            .unwrap();
        extract::page_entries(&meta)
            .is_some_and(|pages| pages.iter().any(|p| p.id == "written-asleep"))
    })
    .await;
    assert!(
        woke.elapsed() < Duration::from_secs(12),
        "{:?}",
        woke.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_unreachable_server_is_offline_and_retried() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let dir = tempfile::tempdir().unwrap();
    let host = Arc::new(TestHost {
        hubs: Mutex::new(HashMap::new()),
        attachments: Arc::new(AttachmentStore::open(dir.path()).unwrap()),
        recorded: Mutex::new(Recorded::default()),
        _dir: tempfile::tempdir().unwrap(),
    });
    let client = Client::new(&format!("http://{addr}"))
        .unwrap()
        .with_token("t");
    let engine = Engine::start(client, host.clone());
    until("offline", || {
        host.recorded.lock().unwrap().account == Some(State::Offline)
    })
    .await;
    let retry = host
        .recorded
        .lock()
        .unwrap()
        .events
        .iter()
        .find_map(|e| match e {
            Event::Account(s) if s.state == State::Offline => {
                Some((s.retry_in_ms, s.message.clone()))
            }
            _ => None,
        })
        .unwrap();
    assert!(retry.0.is_some_and(|ms| ms < 2000), "{retry:?}");
    assert!(retry.1.is_some());
    engine.stop();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_with_its_own_certificate_syncs_once_its_fingerprint_is_pinned() {
    let server = Server::start_with(true).await;
    let pin = server.state.pin().unwrap().to_owned();
    assert_eq!(server.url(), format!("https://{}#pin={pin}", server.addr));
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);

    let unpinned = Client::new(&format!("https://{}", server.addr)).unwrap();
    let error = unpinned.server_info().await.unwrap_err().to_string();
    assert_eq!(error, folio_sync::tls::OWN_CERTIFICATE);

    let wrong = format!("https://{}#pin={}", server.addr, "0".repeat(64));
    let error = Client::new(&wrong)
        .unwrap()
        .server_info()
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), folio_sync::tls::PIN_MISMATCH);

    let plain = Client::new(&format!("http://{}", server.addr)).unwrap();
    assert!(plain.server_info().await.is_err());
    let typed = format!("localhost:{}", server.addr.rsplit_once(':').unwrap().1);
    let error = Client::reach(&typed).await.err().unwrap();
    assert_eq!(error.to_string(), folio_sync::tls::OWN_CERTIFICATE);
    let (pinned, info) = Client::reach(&server.url()).await.unwrap();
    assert_eq!(pinned.pin(), Some(pin.as_str()));
    assert!(!info.open_signup);

    let a = Device::connect(&server, &ann_token);
    let b = Device::connect(&server, &bob_token);
    a.wait_for_workspace(&ws).await;
    b.wait_for_workspace(&ws).await;
    a.add_page(&ws, "page-1", "Office", None);
    a.type_text(&ws, "page-1", None, "Over TLS");
    until("bob sees ann's text over the pinned connection", || {
        b.text(&ws, "page-1") == "Over TLS"
    })
    .await;
    until("both are synced", || {
        a.status(&ws) == Some(State::Synced) && b.status(&ws) == Some(State::Synced)
    })
    .await;
    assert_eq!(server.stored_text(&ws, "page-1"), "Over TLS");
}

#[test]
fn state_vectors_encode_like_yjs() {
    let doc = Doc::new();
    doc.get_or_insert_text("content")
        .insert(&mut doc.transact_mut(), 0, "x");
    let sv = doc.transact().state_vector().encode_v1();
    assert_eq!(
        StateVector::decode_v1(&sv).unwrap(),
        doc.transact().state_vector()
    );
}

#[tokio::test]
async fn a_newer_release_is_found() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/latest.json", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 2048]).await;
            let body = r#"{"version":"1.2.0","notes":"Faster","platforms":{}}"#;
            let answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = socket.write_all(answer.as_bytes()).await;
        }
    });
    let found = folio_sync::releases::newer_than("1.1.9", &url)
        .await
        .unwrap();
    assert_eq!(found.unwrap().notes.as_deref(), Some("Faster"));
    let found = folio_sync::releases::newer_than("1.2.0", &url)
        .await
        .unwrap();
    assert_eq!(found, None);
}
