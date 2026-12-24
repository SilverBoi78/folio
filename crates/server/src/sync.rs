use std::collections::{HashMap, HashSet};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State as Extract;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use folio_core::time;
use folio_protocol::{
    AwarenessUpdate, DENIED_BAD_DOC, DENIED_NOT_A_MEMBER, DENIED_READ_ONLY, DocKey, Frame,
    MSG_SAVED, MSG_UNSUBSCRIBE, Message, SyncMessage, awareness_removal,
};
use futures_util::{SinkExt, StreamExt};
use rusqlite::{Connection, OptionalExtension, params};
use tokio::sync::{Notify, mpsc};
use tokio::time::timeout;
use yrs::StateVector;
use yrs::block::ClientID;
use yrs::sync::awareness::AwarenessUpdateEntry;

use crate::auth::{Session, role_from};
use crate::{AppState, Error, docs};

pub const MAX_MESSAGE_BYTES: usize = 32 << 20;
const OUTBOX: usize = 1024;
const HEADROOM: usize = OUTBOX / 2;
const WRITES_PER_FLUSH: usize = 64;
const PING_EVERY: Duration = Duration::from_secs(30);
const IDLE_TIMEOUT: Duration = Duration::from_secs(75);

type PeerId = u64;

struct Peer {
    user: String,
    session: String,
    tx: mpsc::Sender<Bytes>,
    kick: Arc<Notify>,
    docs: HashSet<DocKey>,
}

struct Presence {
    clock: u32,
    json: Arc<str>,
    peer: PeerId,
}

#[derive(Default)]
struct Room {
    peers: HashSet<PeerId>,
    presence: HashMap<u64, Presence>,
}

#[derive(Default)]
struct Rooms {
    peers: HashMap<PeerId, Peer>,
    rooms: HashMap<DocKey, Room>,
}

#[derive(Default)]
pub struct Hub {
    inner: Mutex<Rooms>,
    next_peer: AtomicU64,
}

impl Rooms {
    fn send(&self, peer: PeerId, bytes: Bytes) {
        if let Some(p) = self.peers.get(&peer)
            && p.tx.try_send(bytes).is_err()
        {
            p.kick.notify_one();
        }
    }

    fn broadcast(&self, key: &DocKey, except: Option<PeerId>, bytes: &Bytes) {
        if let Some(room) = self.rooms.get(key) {
            for &peer in &room.peers {
                if Some(peer) != except {
                    self.send(peer, bytes.clone());
                }
            }
        }
    }

    fn leave_room(&mut self, key: &DocKey, peer: PeerId) {
        if let Some(p) = self.peers.get_mut(&peer) {
            p.docs.remove(key);
        }
        let Some(room) = self.rooms.get_mut(key) else {
            return;
        };
        room.peers.remove(&peer);
        let gone: Vec<(u64, u32)> = room
            .presence
            .iter()
            .filter(|(_, p)| p.peer == peer)
            .map(|(&id, p)| (id, p.clock))
            .collect();
        room.presence.retain(|_, p| p.peer != peer);
        if room.peers.is_empty() {
            self.rooms.remove(key);
        } else if !gone.is_empty() {
            let frame = Frame::new(key.name(), Message::Awareness(awareness_removal(gone)));
            self.broadcast(key, None, &frame.encode().into());
        }
    }

    fn presence(&self, key: &DocKey) -> Option<Bytes> {
        let room = self.rooms.get(key)?;
        if room.presence.is_empty() {
            return None;
        }
        let update = AwarenessUpdate {
            clients: room
                .presence
                .iter()
                .map(|(&id, p)| {
                    (
                        ClientID::new(id),
                        AwarenessUpdateEntry {
                            clock: p.clock,
                            json: p.json.clone(),
                        },
                    )
                })
                .collect(),
        };
        Some(
            Frame::new(key.name(), Message::Awareness(update))
                .encode()
                .into(),
        )
    }

    fn revoke_where(&mut self, keep: impl Fn(&Peer, &DocKey) -> bool) {
        let targets: Vec<(PeerId, DocKey)> = self
            .peers
            .iter()
            .flat_map(|(&id, p)| {
                p.docs
                    .iter()
                    .filter(|k| !keep(p, k))
                    .map(move |k| (id, k.clone()))
            })
            .collect();
        for (peer, key) in targets {
            self.leave_room(&key, peer);
            self.send(peer, denied(&key.name(), DENIED_NOT_A_MEMBER));
        }
    }
}

impl Hub {
    fn lock(&self) -> MutexGuard<'_, Rooms> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn join(&self, session: &Session, tx: mpsc::Sender<Bytes>, kick: Arc<Notify>) -> PeerId {
        let id = self.next_peer.fetch_add(1, Ordering::Relaxed);
        self.lock().peers.insert(
            id,
            Peer {
                user: session.user.id.clone(),
                session: session.id.clone(),
                tx,
                kick,
                docs: HashSet::new(),
            },
        );
        id
    }

    fn leave(&self, peer: PeerId) {
        let mut inner = self.lock();
        let docs: Vec<DocKey> = inner
            .peers
            .get(&peer)
            .map(|p| p.docs.iter().cloned().collect())
            .unwrap_or_default();
        for key in docs {
            inner.leave_room(&key, peer);
        }
        inner.peers.remove(&peer);
    }

    fn subscribe(&self, key: &DocKey, peer: PeerId) {
        let mut inner = self.lock();
        if let Some(p) = inner.peers.get_mut(&peer) {
            p.docs.insert(key.clone());
            inner
                .rooms
                .entry(key.clone())
                .or_default()
                .peers
                .insert(peer);
        }
    }

    fn unsubscribe(&self, key: &DocKey, peer: PeerId) {
        self.lock().leave_room(key, peer);
    }

    fn is_subscribed(&self, key: &DocKey, peer: PeerId) -> bool {
        self.lock()
            .rooms
            .get(key)
            .is_some_and(|room| room.peers.contains(&peer))
    }

    fn send(&self, peer: PeerId, bytes: Bytes) {
        self.lock().send(peer, bytes);
    }

    fn broadcast(&self, key: &DocKey, except: PeerId, bytes: Bytes) {
        self.lock().broadcast(key, Some(except), &bytes);
    }

    fn presence(&self, key: &DocKey) -> Option<Bytes> {
        self.lock().presence(key)
    }

    fn update_presence(&self, key: &DocKey, peer: PeerId, update: &AwarenessUpdate, raw: Bytes) {
        let mut inner = self.lock();
        let Some(room) = inner.rooms.get_mut(key) else {
            return;
        };
        if !room.peers.contains(&peer) {
            return;
        }
        for (id, entry) in &update.clients {
            if &*entry.json == "null" {
                room.presence.remove(&id.get());
            } else {
                room.presence.insert(
                    id.get(),
                    Presence {
                        clock: entry.clock,
                        json: entry.json.clone(),
                        peer,
                    },
                );
            }
        }
        inner.broadcast(key, Some(peer), &raw);
    }

    pub fn revoke(&self, user: &str, workspace: &str) {
        self.lock()
            .revoke_where(|p, k| p.user != user || k.workspace != workspace);
    }

    pub fn close_workspace(&self, workspace: &str) {
        self.lock().revoke_where(|_, k| k.workspace != workspace);
    }

    pub fn kick_session(&self, session: &str) {
        for peer in self.lock().peers.values() {
            if peer.session == session {
                peer.kick.notify_one();
            }
        }
    }

    pub fn kick_user(&self, user: &str, except_session: Option<&str>) {
        for peer in self.lock().peers.values() {
            if peer.user == user && Some(peer.session.as_str()) != except_session {
                peer.kick.notify_one();
            }
        }
    }

    pub fn shutdown(&self) {
        for peer in self.lock().peers.values() {
            peer.kick.notify_one();
        }
    }

    pub fn connections(&self) -> usize {
        self.lock().peers.len()
    }

    pub fn open_docs(&self) -> usize {
        self.lock().rooms.len()
    }
}

fn denied(doc: &str, reason: &str) -> Bytes {
    Frame::new(doc, Message::Auth(Some(reason.into())))
        .encode()
        .into()
}

fn frame(key: &DocKey, message: Message) -> Bytes {
    Frame::new(key.name(), message).encode().into()
}

pub async fn sync_socket(
    Extract(state): Extract<AppState>,
    session: Session,
    ws: WebSocketUpgrade,
) -> Response {
    ws.max_message_size(MAX_MESSAGE_BYTES)
        .max_frame_size(MAX_MESSAGE_BYTES)
        .on_upgrade(move |socket| run(state, session, socket))
}

async fn run(state: AppState, session: Session, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Bytes>(OUTBOX);
    let kick = Arc::new(Notify::new());
    let drained = Arc::new(Notify::new());
    let peer = state.hub.join(&session, tx.clone(), kick.clone());
    tracing::debug!("{} connected", session.user.username);

    let progress = drained.clone();
    let mut writer = tokio::spawn(async move {
        let start = tokio::time::Instant::now() + PING_EVERY;
        let mut ping = tokio::time::interval_at(start, PING_EVERY);
        loop {
            let message = tokio::select! {
                next = rx.recv() => match next {
                    Some(bytes) => WsMessage::Binary(bytes),
                    None => break,
                },
                _ = ping.tick() => WsMessage::Ping(Bytes::new()),
            };
            let queued = std::iter::from_fn(|| rx.try_recv().ok().map(WsMessage::Binary));
            for message in std::iter::once(message).chain(queued.take(WRITES_PER_FLUSH)) {
                if sink.feed(message).await.is_err() {
                    return;
                }
                progress.notify_one();
            }
            if sink.flush().await.is_err() {
                return;
            }
        }
        let _ = sink.send(WsMessage::Close(None)).await;
    });

    let conn = Conn {
        state: state.clone(),
        peer,
        session: session.id,
    };
    loop {
        let next = tokio::select! {
            _ = kick.notified() => break,
            next = async {
                while tx.capacity() < HEADROOM && !tx.is_closed() {
                    timeout(IDLE_TIMEOUT, drained.notified()).await.ok()?;
                }
                timeout(IDLE_TIMEOUT, stream.next()).await.ok()?
            } => next,
        };
        let Some(Ok(message)) = next else {
            break;
        };
        match message {
            WsMessage::Binary(bytes) => {
                if conn.handle(bytes).await.is_break() {
                    break;
                }
            }
            WsMessage::Close(_) => break,
            _ => {}
        }
    }

    state.hub.leave(peer);
    drop(tx);
    if timeout(Duration::from_secs(5), &mut writer).await.is_err() {
        writer.abort();
    }
    tracing::debug!("{} disconnected", session.user.username);
}

enum Access {
    Role(folio_protocol::api::Role),
    NotMember,
    SessionGone,
}

fn access(conn: &Connection, session: &str, workspace: &str) -> rusqlite::Result<Access> {
    let row: Option<Option<String>> = conn
        .prepare_cached(
            "SELECT m.role FROM sessions s
             LEFT JOIN members m ON m.user_id = s.user_id AND m.workspace_id = ?2
             WHERE s.id = ?1 AND s.expires_at > ?3",
        )?
        .query_row(params![session, workspace, time::now_ms()], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(match row {
        None => Access::SessionGone,
        Some(None) => Access::NotMember,
        Some(Some(role)) => Access::Role(role_from(&role)),
    })
}

enum Outcome {
    Saved,
    Ignored,
    ReadOnly,
    NotMember,
    SessionGone,
}

struct Conn {
    state: AppState,
    peer: PeerId,
    session: String,
}

impl Conn {
    async fn handle(&self, bytes: Bytes) -> ControlFlow<()> {
        let frame = match Frame::decode(&bytes) {
            Ok(frame) => frame,
            Err(e) => {
                tracing::debug!("ignored a frame: {e}");
                return ControlFlow::Continue(());
            }
        };
        let Some(key) = DocKey::parse(&frame.doc) else {
            self.state
                .hub
                .send(self.peer, denied(&frame.doc, DENIED_BAD_DOC));
            return ControlFlow::Continue(());
        };
        let hub = &self.state.hub;
        match frame.message {
            Message::Sync(SyncMessage::SyncStep1(sv)) => return self.subscribe(key, sv).await,
            Message::Sync(SyncMessage::SyncStep2(update) | SyncMessage::Update(update)) => {
                return self.update(key, update).await;
            }
            Message::Awareness(update) => hub.update_presence(&key, self.peer, &update, bytes),
            Message::AwarenessQuery => {
                if hub.is_subscribed(&key, self.peer)
                    && let Some(presence) = hub.presence(&key)
                {
                    hub.send(self.peer, presence);
                }
            }
            Message::Custom(MSG_UNSUBSCRIBE, _) => hub.unsubscribe(&key, self.peer),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    async fn subscribe(&self, key: DocKey, remote: StateVector) -> ControlFlow<()> {
        let (state, session, peer) = (self.state.clone(), self.session.clone(), self.peer);
        let step = key.clone();
        let result = self
            .state
            .db
            .call(move |c| {
                match access(c, &session, &step.workspace)? {
                    Access::Role(_) => {}
                    Access::NotMember => return Ok(Err(Outcome::NotMember)),
                    Access::SessionGone => return Ok(Err(Outcome::SessionGone)),
                }
                state.hub.subscribe(&step, peer);
                docs::sync_step(c, &step, &remote).map(Ok)
            })
            .await;
        let hub = &self.state.hub;
        match result {
            Ok(Ok((update, server_sv))) => {
                hub.send(
                    peer,
                    frame(&key, Message::Sync(SyncMessage::SyncStep2(update))),
                );
                hub.send(
                    peer,
                    frame(&key, Message::Sync(SyncMessage::SyncStep1(server_sv))),
                );
                if let Some(presence) = hub.presence(&key) {
                    hub.send(peer, presence);
                }
            }
            Ok(Err(outcome)) => return self.refuse(&key, outcome),
            Err(e) => tracing::error!("could not sync {}: {e}", key.name()),
        }
        ControlFlow::Continue(())
    }

    async fn update(&self, key: DocKey, update: Vec<u8>) -> ControlFlow<()> {
        let Some(empty) = docs::is_empty_update(&update) else {
            tracing::debug!("ignored a malformed update to {}", key.name());
            return ControlFlow::Continue(());
        };
        let (state, session, peer) = (self.state.clone(), self.session.clone(), self.peer);
        let target = key.clone();
        let result = self
            .state
            .db
            .call(move |c| {
                let role = match access(c, &session, &target.workspace)? {
                    Access::Role(role) => role,
                    Access::NotMember => return Ok(Outcome::NotMember),
                    Access::SessionGone => return Ok(Outcome::SessionGone),
                };
                if empty {
                    return Ok(Outcome::Ignored);
                }
                if !role.can_edit() {
                    return Ok(Outcome::ReadOnly);
                }
                if docs::append(c, &target, &update)? >= docs::COMPACT_THRESHOLD {
                    docs::compact(c, &target)?;
                }
                state.hub.broadcast(
                    &target,
                    peer,
                    frame(&target, Message::Sync(SyncMessage::Update(update))),
                );
                Ok::<_, Error>(Outcome::Saved)
            })
            .await;
        match result {
            Ok(Outcome::Saved) => {
                self.state
                    .hub
                    .send(peer, frame(&key, Message::Custom(MSG_SAVED, Vec::new())));
                ControlFlow::Continue(())
            }
            Ok(Outcome::Ignored) => ControlFlow::Continue(()),
            Ok(outcome) => self.refuse(&key, outcome),
            Err(e) => {
                tracing::error!("could not save an update to {}: {e}", key.name());
                ControlFlow::Continue(())
            }
        }
    }

    fn refuse(&self, key: &DocKey, outcome: Outcome) -> ControlFlow<()> {
        let hub = &self.state.hub;
        match outcome {
            Outcome::SessionGone => return ControlFlow::Break(()),
            Outcome::NotMember => {
                hub.unsubscribe(key, self.peer);
                hub.send(self.peer, denied(&key.name(), DENIED_NOT_A_MEMBER));
            }
            Outcome::ReadOnly => hub.send(self.peer, denied(&key.name(), DENIED_READ_ONLY)),
            Outcome::Saved | Outcome::Ignored => {}
        }
        ControlFlow::Continue(())
    }
}
