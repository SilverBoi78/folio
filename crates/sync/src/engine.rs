use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use folio_core::hub::lock;
use folio_core::{AttachmentStore, extract};
use folio_protocol::api::{Me, Role};
use folio_protocol::{
    AwarenessUpdate, DENIED_NOT_A_MEMBER, DENIED_READ_ONLY, DocKey, Frame, MSG_SAVED,
    MSG_UNSUBSCRIBE, Message, SyncMessage,
};
use serde::Serialize;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{ReadTxn, StateVector, Transact, Update};

use crate::attachments::{self, Job};
use crate::platform::{
    self, HEARS_PINGS, Incoming, Instant, Refused, Shared, Socket, interval_at, log, sleep,
    sleep_until, timeout,
};
use crate::{Client, Error, SYNC_ORIGIN, SharedHub};

const IDLE_TIMEOUT: Duration = Duration::from_secs(75);
const FIRST_RETRY: Duration = Duration::from_secs(1);
const MAX_RETRY: Duration = Duration::from_secs(60);
const STABLE_SESSION: Duration = Duration::from_secs(30);
const REFRESH_EVERY: Duration = Duration::from_secs(120);
const FRAMES_AT_ONCE: usize = 250;
const PAGES_AT_ONCE: usize = 500;
const GATHER_FOR: Duration = Duration::from_millis(150);
const BIG_DOWNLOAD: usize = 50;
const KEEP_ALIVE: Duration = Duration::from_secs(30);
const PROVE_WITHIN: Duration = Duration::from_secs(5);

pub struct Target {
    pub workspace: String,
    pub role: Role,
    pub hub: SharedHub,
}

pub trait Host: Shared + 'static {
    fn workspaces(&self, me: &Me) -> Vec<Target>;
    fn event(&self, event: Event);
    fn attachments(&self) -> Arc<AttachmentStore>;

    fn keeps_images(&self) -> bool {
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Connecting,
    Offline,
    Syncing,
    Synced,
    SignedOut,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: State,
    pub message: Option<String>,
    pub retry_in_ms: Option<u64>,
}

impl Status {
    fn new(state: State, message: Option<String>) -> Self {
        Self {
            state,
            message,
            retry_in_ms: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Account(Status),
    Me(Me),
    Workspace {
        workspace: String,
        status: Status,
    },
    Presence {
        workspace: String,
        doc: String,
        update: Vec<u8>,
    },
    AttachmentReady {
        id: String,
    },
    Problem {
        workspace: String,
        message: String,
    },
}

pub(crate) enum Command {
    Local {
        workspace: String,
        doc: String,
        update: Vec<u8>,
    },
    Presence {
        workspace: String,
        doc: String,
        update: Vec<u8>,
    },
    QueryPresence {
        workspace: String,
        doc: String,
    },
    Refresh,
    Reconnect,
    Stop,
    Me(Result<Me, Error>),
    Pending {
        workspace: String,
        uploads: usize,
    },
}

#[derive(Clone)]
pub struct Engine {
    tx: UnboundedSender<Command>,
}

impl Engine {
    pub fn start(client: Client, host: Arc<dyn Host>) -> Engine {
        let (tx, rx) = mpsc::unbounded_channel();
        let jobs = attachments::spawn(client.clone(), host.clone(), tx.clone());
        let runner = Runner {
            client,
            host,
            tx: tx.clone(),
            rx,
            jobs,
            workspaces: HashMap::new(),
            out: None,
            refresh_due: false,
            arrived: Arrived::default(),
            account: Status::new(State::Connecting, None),
        };
        platform::spawn(runner.run());
        Engine { tx }
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(Command::Refresh);
    }

    pub fn reconnect(&self) {
        let _ = self.tx.send(Command::Reconnect);
    }

    pub fn send_presence(&self, workspace: &str, doc: &str, update: Vec<u8>) {
        let _ = self.tx.send(Command::Presence {
            workspace: workspace.to_owned(),
            doc: doc.to_owned(),
            update,
        });
    }

    pub fn query_presence(&self, workspace: &str, doc: &str) {
        let _ = self.tx.send(Command::QueryPresence {
            workspace: workspace.to_owned(),
            doc: doc.to_owned(),
        });
    }

    pub fn stop(&self) {
        let _ = self.tx.send(Command::Stop);
    }
}

#[derive(Default)]
struct DocSync {
    awaiting: bool,
    unacked: usize,
}

impl DocSync {
    fn busy(&self) -> bool {
        self.awaiting || self.unacked > 0
    }
}

#[derive(Default)]
struct Docs {
    all: HashMap<String, DocSync>,
    busy: usize,
}

impl Docs {
    fn contains(&self, doc: &str) -> bool {
        self.all.contains_key(doc)
    }

    fn subscribe(&mut self, doc: &str) {
        self.all.entry(doc.to_owned()).or_default();
        self.update(doc, |d| d.awaiting = true);
    }

    fn update(&mut self, doc: &str, change: impl FnOnce(&mut DocSync)) {
        let Some(entry) = self.all.get_mut(doc) else {
            return;
        };
        self.busy -= usize::from(entry.busy());
        change(entry);
        self.busy += usize::from(entry.busy());
    }

    fn sent(&mut self, doc: &str) {
        self.update(doc, |d| d.unacked += 1);
    }

    fn acked(&mut self, doc: &str) {
        self.update(doc, |d| d.unacked = d.unacked.saturating_sub(1));
    }

    fn remove(&mut self, doc: &str) -> bool {
        match self.all.remove(doc) {
            Some(entry) => {
                self.busy -= usize::from(entry.busy());
                true
            }
            None => false,
        }
    }

    fn clear(&mut self) {
        self.all.clear();
        self.busy = 0;
    }
}

struct Ws {
    id: String,
    role: Role,
    hub: SharedHub,
    meta: yrs::Doc,
    pages: HashSet<String>,
    docs: Docs,
    uploads: usize,
    rejected: bool,
    removed: bool,
    shown: Option<Status>,
}

impl Ws {
    fn open(target: Target) -> Self {
        let meta = {
            let hub = lock(&target.hub);
            hub.store().load(&target.workspace).unwrap_or_default()
        };
        let pages = extract::page_ids(&meta);
        Self {
            id: target.workspace,
            role: target.role,
            hub: target.hub,
            meta,
            pages,
            docs: Docs::default(),
            uploads: 0,
            rejected: false,
            removed: false,
            shown: None,
        }
    }

    fn apply_to_meta(&mut self, update: &[u8]) -> (Vec<String>, Vec<String>) {
        if let Ok(update) = Update::decode_v1(update) {
            let _ = self.meta.transact_mut().apply_update(update);
        }
        let now = extract::page_ids(&self.meta);
        let added = now.difference(&self.pages).cloned().collect();
        let removed = self.pages.difference(&now).cloned().collect();
        self.pages = now;
        (added, removed)
    }

    fn all_docs(&self) -> Vec<String> {
        let mut ids: Vec<String> = Vec::with_capacity(self.pages.len() + 1);
        ids.push(self.id.clone());
        let stored = lock(&self.hub).store().doc_ids().unwrap_or_default();
        let mut seen: HashSet<&str> = HashSet::from([self.id.as_str()]);
        for id in self.pages.iter().chain(stored.iter()) {
            if seen.insert(id) {
                ids.push(id.clone());
            }
        }
        ids
    }

    fn busy(&self) -> bool {
        self.uploads > 0 || self.docs.busy > 0
    }

    fn install_observer(&self, tx: UnboundedSender<Command>) {
        let workspace = self.id.clone();
        lock(&self.hub).set_observer(Some(Box::new(move |doc, update, origin| {
            if origin != Some(SYNC_ORIGIN) {
                let _ = tx.send(Command::Local {
                    workspace: workspace.clone(),
                    doc: doc.to_owned(),
                    update: update.to_vec(),
                });
            }
        })));
    }

    fn remove_observer(&self) {
        lock(&self.hub).set_observer(None);
    }
}

enum Ended {
    Stopped,
    SignedOut,
    Failed(String),
    Dropped(String, Duration),
}

enum Raced<T> {
    Done(T),
    Woken,
    Stopped,
}

struct Runner {
    client: Client,
    host: Arc<dyn Host>,
    tx: UnboundedSender<Command>,
    rx: UnboundedReceiver<Command>,
    jobs: UnboundedSender<Job>,
    workspaces: HashMap<String, Ws>,
    out: Option<UnboundedSender<Vec<u8>>>,
    refresh_due: bool,
    arrived: Arrived,
    account: Status,
}

#[derive(Default)]
struct Arrived {
    pages: HashMap<String, Vec<(String, Vec<u8>)>>,
    count: usize,
    since: Option<Instant>,
}

impl Runner {
    async fn run(mut self) {
        let mut retry = FIRST_RETRY;
        loop {
            self.set_account(Status::new(State::Connecting, None));
            let message = match self.connect().await {
                Ended::Stopped => break,
                Ended::SignedOut => {
                    self.set_account(Status::new(
                        State::SignedOut,
                        Some("Your sign-in has ended. Sign in again to keep syncing.".into()),
                    ));
                    self.idle_until_stopped().await;
                    break;
                }
                Ended::Failed(message) => message,
                Ended::Dropped(message, lasted) => {
                    if lasted >= STABLE_SESSION {
                        retry = FIRST_RETRY;
                    }
                    message
                }
            };
            let wait = jittered(retry);
            self.set_account(Status {
                state: State::Offline,
                message: Some(message),
                retry_in_ms: Some(wait.as_millis() as u64),
            });
            match self.race(sleep(wait), true).await {
                Raced::Stopped => break,
                Raced::Woken => retry = FIRST_RETRY,
                Raced::Done(()) => retry = (retry * 2).min(MAX_RETRY),
            }
        }
        for ws in self.workspaces.values() {
            ws.remove_observer();
        }
        let _ = self.jobs.send(Job::Stop);
    }

    async fn connect(&mut self) -> Ended {
        let client = self.client.clone();
        let me = match self.race(async move { client.me().await }, false).await {
            Raced::Stopped => return Ended::Stopped,
            Raced::Woken => unreachable!("only sleeps can be woken"),
            Raced::Done(Err(e)) if e.is_unauthorized() => return Ended::SignedOut,
            Raced::Done(Err(e)) => return Ended::Failed(e.to_string()),
            Raced::Done(Ok(me)) => me,
        };
        self.reconcile(&me);

        let socket = match self
            .race(platform::connect(self.client.clone()), false)
            .await
        {
            Raced::Stopped => return Ended::Stopped,
            Raced::Woken => unreachable!("only sleeps can be woken"),
            Raced::Done(Ok(socket)) => socket,
            Raced::Done(Err(Refused::SignedOut)) => return Ended::SignedOut,
            Raced::Done(Err(Refused::Failed(message))) => return Ended::Failed(message),
        };
        self.session(socket).await
    }

    async fn session(&mut self, socket: Socket) -> Ended {
        let Socket {
            out,
            mut incoming,
            finished,
        } = socket;
        self.out = Some(out);
        self.set_account(Status::new(State::Synced, None));
        let ids: Vec<String> = self.workspaces.keys().cloned().collect();
        for id in &ids {
            self.subscribe_all(id);
        }
        self.show_all();
        if std::mem::take(&mut self.refresh_due) {
            self.refresh();
        }

        let started = Instant::now();
        let mut heard = started;
        let mut refresh = interval_at(started + REFRESH_EVERY, REFRESH_EVERY);
        let mut keep_alive = interval_at(started + KEEP_ALIVE, KEEP_ALIVE);
        let mut prove_by: Option<Instant> = None;
        let mut held_back = None;
        let ended = loop {
            if let Some(event) = held_back.take() {
                match event {
                    Incoming::Closed(why) => break Ended::Dropped(why, started.elapsed()),
                    Incoming::Frame(_) | Incoming::Alive => {}
                }
            }
            tokio::select! {
                _ = refresh.tick() => self.refresh(),
                _ = keep_alive.tick(), if !HEARS_PINGS => {
                    if !self.ask_for_a_sign_of_life() {
                        heard = Instant::now();
                    }
                }
                () = sleep_until(self.arrived.since.unwrap_or(started) + GATHER_FOR),
                    if self.arrived.since.is_some() => self.save_pages(),
                () = sleep_until(prove_by.unwrap_or(heard + IDLE_TIMEOUT)) => {
                    self.client.forget_connections();
                    break Ended::Dropped("The server stopped answering.".into(), started.elapsed());
                }
                next = incoming.recv() => {
                    heard = Instant::now();
                    prove_by = None;
                    match next {
                        None => {
                            break Ended::Dropped("The server closed the connection.".into(), started.elapsed());
                        }
                        Some(Incoming::Closed(why)) => break Ended::Dropped(why, started.elapsed()),
                        Some(Incoming::Frame(bytes)) => {
                            let mut frames = vec![bytes];
                            while frames.len() < FRAMES_AT_ONCE {
                                match incoming.try_recv() {
                                    Ok(Incoming::Frame(bytes)) => frames.push(bytes),
                                    Ok(other) => {
                                        held_back = Some(other);
                                        break;
                                    }
                                    Err(_) => break,
                                }
                            }
                            self.on_frames(&frames);
                        }
                        Some(Incoming::Alive) => {}
                    }
                }
                command = self.rx.recv() => match command {
                    None | Some(Command::Stop) => break Ended::Stopped,
                    Some(Command::Reconnect) => {
                        if prove_by.is_none() && self.ask_for_a_sign_of_life() {
                            prove_by = Some(Instant::now() + PROVE_WITHIN);
                        }
                    }
                    Some(command) => {
                        if let Some(ended) = self.online(command) {
                            break ended;
                        }
                    }
                },
            }
        };

        self.save_pages();
        self.out = None;
        if timeout(Duration::from_secs(2), finished).await.is_err() {
            log("the sync connection didn't close in time");
        }
        for ws in self.workspaces.values_mut() {
            ws.docs.clear();
        }
        ended
    }

    async fn race<F: Future>(&mut self, future: F, wakeable: bool) -> Raced<F::Output> {
        tokio::pin!(future);
        loop {
            tokio::select! {
                out = &mut future => return Raced::Done(out),
                command = self.rx.recv() => match command {
                    None | Some(Command::Stop) => return Raced::Stopped,
                    Some(Command::Reconnect | Command::Refresh) if wakeable => return Raced::Woken,
                    Some(command) => self.offline(command),
                },
            }
        }
    }

    async fn idle_until_stopped(&mut self) {
        while let Some(command) = self.rx.recv().await {
            if matches!(command, Command::Stop) {
                return;
            }
        }
    }

    fn offline(&mut self, command: Command) {
        match command {
            Command::Pending { workspace, uploads } => self.set_uploads(&workspace, uploads),
            Command::Me(Ok(me)) => self.reconcile(&me),
            Command::Refresh => self.refresh_due = true,
            Command::Local {
                workspace,
                doc,
                update,
            } => {
                if let Some(ws) = self.workspaces.get_mut(&workspace)
                    && doc == workspace
                {
                    ws.apply_to_meta(&update);
                }
            }
            _ => {}
        }
    }

    fn online(&mut self, command: Command) -> Option<Ended> {
        match command {
            Command::Local {
                workspace,
                doc,
                update,
            } => self.local_update(&workspace, &doc, &update),
            Command::Presence {
                workspace,
                doc,
                update,
            } => {
                if self.is_subscribed(&workspace, &doc)
                    && let Ok(update) = AwarenessUpdate::decode_v1(&update)
                {
                    self.send(&workspace, &doc, Message::Awareness(update));
                }
            }
            Command::QueryPresence { workspace, doc } => {
                if self.is_subscribed(&workspace, &doc) {
                    self.send(&workspace, &doc, Message::AwarenessQuery);
                }
            }
            Command::Refresh => self.refresh(),
            Command::Reconnect | Command::Stop => {}
            Command::Me(Ok(me)) => self.reconcile(&me),
            Command::Me(Err(e)) if e.is_unauthorized() => return Some(Ended::SignedOut),
            Command::Me(Err(_)) => {}
            Command::Pending { workspace, uploads } => self.set_uploads(&workspace, uploads),
        }
        None
    }

    fn ask_for_a_sign_of_life(&self) -> bool {
        let Some(ws) = self.workspaces.values().next() else {
            return false;
        };
        let sv = ws.meta.transact().state_vector();
        self.send(&ws.id, &ws.id, Message::Sync(SyncMessage::SyncStep1(sv)));
        true
    }

    fn refresh(&self) {
        let client = self.client.clone();
        let tx = self.tx.clone();
        platform::spawn(async move {
            let _ = tx.send(Command::Me(client.me().await));
        });
    }

    fn reconcile(&mut self, me: &Me) {
        self.host.event(Event::Me(me.clone()));
        let targets = self.host.workspaces(me);
        let wanted: HashSet<String> = targets.iter().map(|t| t.workspace.clone()).collect();
        let gone: Vec<String> = self
            .workspaces
            .keys()
            .filter(|id| !wanted.contains(*id))
            .cloned()
            .collect();
        for id in gone {
            self.drop_workspace(&id);
        }
        for target in targets {
            let id = target.workspace.clone();
            let reopened = self
                .workspaces
                .get(&id)
                .is_some_and(|ws| !Arc::ptr_eq(&ws.hub, &target.hub));
            if reopened {
                self.drop_workspace(&id);
            }
            let fresh = match self.workspaces.get_mut(&id) {
                Some(ws) => {
                    if ws.role != target.role {
                        ws.role = target.role;
                        ws.rejected = false;
                    }
                    std::mem::take(&mut ws.removed)
                }
                None => {
                    let ws = Ws::open(target);
                    ws.install_observer(self.tx.clone());
                    self.workspaces.insert(id.clone(), ws);
                    true
                }
            };
            if fresh && self.out.is_some() {
                self.subscribe_all(&id);
            }
        }
        self.show_all();
    }

    fn drop_workspace(&mut self, id: &str) {
        let Some(ws) = self.workspaces.remove(id) else {
            return;
        };
        ws.remove_observer();
        for doc in ws.docs.all.keys() {
            self.send(id, doc, Message::Custom(MSG_UNSUBSCRIBE, Vec::new()));
        }
        let _ = self.jobs.send(Job::Forget {
            workspace: id.to_owned(),
        });
    }

    fn subscribe_all(&mut self, workspace: &str) {
        let Some(ws) = self.workspaces.get(workspace) else {
            return;
        };
        let docs = ws.all_docs();
        let (hub, can_upload) = (ws.hub.clone(), ws.role.can_edit());
        for doc in &docs {
            self.subscribe(workspace, doc);
            if doc != workspace {
                let _ = self.jobs.send(Job::Check {
                    workspace: workspace.to_owned(),
                    hub: hub.clone(),
                    doc: doc.clone(),
                    can_upload,
                });
            }
        }
    }

    fn subscribe(&mut self, workspace: &str, doc: &str) {
        let Some(ws) = self.workspaces.get_mut(workspace) else {
            return;
        };
        let sv = match lock(&ws.hub).store().state_vector(doc) {
            Ok(sv) => StateVector::decode_v1(&sv).unwrap_or_default(),
            Err(e) => {
                log(&format!("couldn't read {doc}: {e}"));
                return;
            }
        };
        ws.docs.subscribe(doc);
        self.send(workspace, doc, Message::Sync(SyncMessage::SyncStep1(sv)));
    }

    fn unsubscribe(&mut self, workspace: &str, doc: &str) {
        if let Some(ws) = self.workspaces.get_mut(workspace)
            && ws.docs.remove(doc)
        {
            self.send(workspace, doc, Message::Custom(MSG_UNSUBSCRIBE, Vec::new()));
        }
    }

    fn is_subscribed(&self, workspace: &str, doc: &str) -> bool {
        self.workspaces
            .get(workspace)
            .is_some_and(|ws| ws.docs.contains(doc))
    }

    fn local_update(&mut self, workspace: &str, doc: &str, update: &[u8]) {
        let Some(ws) = self.workspaces.get_mut(workspace) else {
            return;
        };
        let (added, removed) = if doc == workspace {
            ws.apply_to_meta(update)
        } else {
            (Vec::new(), Vec::new())
        };
        let can_edit = ws.role.can_edit();
        let hub = ws.hub.clone();
        for page in removed {
            self.unsubscribe(workspace, &page);
        }
        for page in added {
            if page != doc && !self.is_subscribed(workspace, &page) {
                self.subscribe(workspace, &page);
            }
        }
        if !self.is_subscribed(workspace, doc) {
            self.subscribe(workspace, doc);
        }
        if can_edit && !is_empty(update) {
            self.send(
                workspace,
                doc,
                Message::Sync(SyncMessage::Update(update.to_vec())),
            );
            if let Some(ws) = self.workspaces.get_mut(workspace) {
                ws.docs.sent(doc);
            }
            if doc != workspace {
                let _ = self.jobs.send(Job::Check {
                    workspace: workspace.to_owned(),
                    hub,
                    doc: doc.to_owned(),
                    can_upload: true,
                });
            }
        }
        self.show(workspace);
    }

    fn on_frames(&mut self, frames: &[Vec<u8>]) {
        for bytes in frames {
            let Ok(frame) = Frame::decode(bytes) else {
                continue;
            };
            match self.page_update(frame) {
                Ok((workspace, doc, update)) => {
                    let pages = self.arrived.pages.entry(workspace).or_default();
                    pages.push((doc, update));
                    self.arrived.count += 1;
                    self.arrived.since.get_or_insert_with(Instant::now);
                }
                Err(frame) => {
                    let about_pages =
                        DocKey::parse(&frame.doc).is_some_and(|key| key.doc != key.workspace);
                    if !about_pages {
                        self.save_pages();
                    }
                    self.on_frame(*frame);
                }
            }
        }
        let more_to_come = self
            .workspaces
            .values()
            .any(|ws| ws.docs.busy > BIG_DOWNLOAD);
        if !more_to_come || self.arrived.count >= PAGES_AT_ONCE {
            self.save_pages();
        }
    }

    fn page_update(&mut self, frame: Frame) -> Result<(String, String, Vec<u8>), Box<Frame>> {
        let Some(key) = DocKey::parse(&frame.doc) else {
            return Err(Box::new(frame));
        };
        let Some(ws) = self
            .workspaces
            .get_mut(&key.workspace)
            .filter(|_| key.doc != key.workspace)
        else {
            return Err(Box::new(frame));
        };
        match frame.message {
            Message::Sync(SyncMessage::SyncStep2(update)) if !is_empty(&update) => {
                ws.docs.update(&key.doc, |d| d.awaiting = false);
                Ok((key.workspace, key.doc, update))
            }
            Message::Sync(SyncMessage::Update(update)) if !is_empty(&update) => {
                Ok((key.workspace, key.doc, update))
            }
            message => Err(Box::new(Frame {
                doc: frame.doc,
                message,
            })),
        }
    }

    fn save_pages(&mut self) {
        let arrived = std::mem::take(&mut self.arrived);
        for (workspace, updates) in arrived.pages {
            let Some(ws) = self.workspaces.get(&workspace) else {
                continue;
            };
            let hub = ws.hub.clone();
            let can_upload = ws.role.can_edit();
            let together: Vec<(&str, &[u8])> = updates
                .iter()
                .map(|(doc, update)| (doc.as_str(), update.as_slice()))
                .collect();
            if lock(&hub)
                .apply_updates(&together, Some(SYNC_ORIGIN))
                .is_err()
            {
                for (doc, update) in &together {
                    if let Err(e) = lock(&hub).apply_update(doc, update, Some(SYNC_ORIGIN)) {
                        log(&format!("couldn't apply an update to {doc}: {e}"));
                    }
                }
            }
            for (doc, _) in updates {
                let _ = self.jobs.send(Job::Check {
                    workspace: workspace.clone(),
                    hub: hub.clone(),
                    doc,
                    can_upload,
                });
            }
            self.show(&workspace);
        }
    }

    fn on_frame(&mut self, frame: Frame) {
        let Some(key) = DocKey::parse(&frame.doc) else {
            return;
        };
        let (workspace, doc) = (key.workspace.as_str(), key.doc.as_str());
        let Some(ws) = self.workspaces.get_mut(workspace) else {
            return;
        };
        match frame.message {
            Message::Sync(SyncMessage::SyncStep2(update)) => {
                ws.docs.update(doc, |d| d.awaiting = false);
                self.remote_update(workspace, doc, &update);
            }
            Message::Sync(SyncMessage::Update(update)) => {
                self.remote_update(workspace, doc, &update)
            }
            Message::Sync(SyncMessage::SyncStep1(sv)) => self.answer(workspace, doc, &sv),
            Message::Awareness(update) => self.host.event(Event::Presence {
                workspace: workspace.to_owned(),
                doc: doc.to_owned(),
                update: update.encode_v1(),
            }),
            Message::Custom(MSG_SAVED, _) => ws.docs.acked(doc),
            Message::Auth(Some(reason)) if reason == DENIED_READ_ONLY => {
                ws.docs.acked(doc);
                if !std::mem::replace(&mut ws.rejected, true) {
                    self.refresh();
                }
            }
            Message::Auth(Some(reason)) if reason == DENIED_NOT_A_MEMBER => {
                ws.docs.clear();
                if !std::mem::replace(&mut ws.removed, true) {
                    self.refresh();
                }
            }
            _ => {}
        }
        self.show(workspace);
    }

    fn remote_update(&mut self, workspace: &str, doc: &str, update: &[u8]) {
        if is_empty(update) {
            return;
        }
        let Some(ws) = self.workspaces.get_mut(workspace) else {
            return;
        };
        let applied = lock(&ws.hub).apply_update(doc, update, Some(SYNC_ORIGIN));
        if let Err(e) = applied {
            log(&format!("couldn't apply an update to {doc}: {e}"));
            return;
        }
        let hub = ws.hub.clone();
        let can_upload = ws.role.can_edit();
        if doc == workspace {
            let (added, removed) = ws.apply_to_meta(update);
            for page in removed {
                self.unsubscribe(workspace, &page);
                if let Err(e) = lock(&hub).delete(&page) {
                    log(&format!("couldn't remove {page}: {e}"));
                }
            }
            for page in added {
                if !self.is_subscribed(workspace, &page) {
                    self.subscribe(workspace, &page);
                }
            }
        } else {
            let _ = self.jobs.send(Job::Check {
                workspace: workspace.to_owned(),
                hub,
                doc: doc.to_owned(),
                can_upload,
            });
        }
    }

    fn answer(&mut self, workspace: &str, doc: &str, sv: &StateVector) {
        let Some(ws) = self.workspaces.get(workspace) else {
            return;
        };
        if !ws.role.can_edit() {
            return;
        }
        let diff = match lock(&ws.hub).store().encode_diff(doc, &sv.encode_v1()) {
            Ok(diff) => diff,
            Err(e) => {
                log(&format!("couldn't diff {doc}: {e}"));
                return;
            }
        };
        if is_empty(&diff) {
            return;
        }
        self.send(workspace, doc, Message::Sync(SyncMessage::SyncStep2(diff)));
        if let Some(ws) = self.workspaces.get_mut(workspace) {
            ws.docs.sent(doc);
        }
    }

    fn send(&self, workspace: &str, doc: &str, message: Message) {
        if let Some(out) = &self.out {
            let frame = Frame::new(format!("{workspace}/{doc}"), message);
            let _ = out.send(frame.encode());
        }
    }

    fn set_uploads(&mut self, workspace: &str, uploads: usize) {
        if let Some(ws) = self.workspaces.get_mut(workspace) {
            ws.uploads = uploads;
        }
        self.show(workspace);
    }

    fn set_account(&mut self, status: Status) {
        if self.account != status {
            self.account = status.clone();
            self.host.event(Event::Account(status));
        }
        self.show_all();
    }

    fn show_all(&mut self) {
        let ids: Vec<String> = self.workspaces.keys().cloned().collect();
        for id in ids {
            self.show(&id);
        }
    }

    fn show(&mut self, workspace: &str) {
        let connected = self.out.is_some();
        let account = self.account.clone();
        let Some(ws) = self.workspaces.get_mut(workspace) else {
            return;
        };
        let status = if !connected {
            account
        } else if ws.removed {
            Status::new(
                State::Error,
                Some("You no longer have access to this workspace.".into()),
            )
        } else if ws.rejected {
            Status::new(
                State::Error,
                Some(
                    "You can only view this workspace, so changes made here can't be shared."
                        .into(),
                ),
            )
        } else if ws.busy() {
            Status::new(State::Syncing, None)
        } else {
            Status::new(State::Synced, None)
        };
        if ws.shown.as_ref() != Some(&status) {
            ws.shown = Some(status.clone());
            self.host.event(Event::Workspace {
                workspace: workspace.to_owned(),
                status,
            });
        }
    }
}

fn is_empty(update: &[u8]) -> bool {
    Update::decode_v1(update).map_or(true, |u| u.is_empty())
}

fn jittered(base: Duration) -> Duration {
    let spread = folio_core::time::now_ms().rem_euclid(1000) as f64;
    let factor = 0.8 + spread / 2500.0;
    base.mul_f64(factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retries_spread_out_around_the_base() {
        for _ in 0..50 {
            let d = jittered(Duration::from_secs(10));
            assert!(
                d >= Duration::from_secs(8) && d <= Duration::from_secs(12),
                "{d:?}"
            );
        }
    }

    #[test]
    fn empty_updates_are_recognized() {
        assert!(is_empty(Update::EMPTY_V1));
        assert!(is_empty(&[0xff]));
        let doc = yrs::Doc::new();
        let text = doc.get_or_insert_text("t");
        yrs::Text::insert(&text, &mut doc.transact_mut(), 0, "x");
        let update =
            yrs::ReadTxn::encode_state_as_update_v1(&doc.transact(), &StateVector::default());
        assert!(!is_empty(&update));
    }
}
