#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;
use std::time::Duration;

use folio_protocol::{Frame, MSG_SAVED, Message, SyncMessage};
use folio_server::{AppState, Config, State, accounts, auth, workspaces};
use futures_util::{SinkExt, StreamExt};
use reqwest::{Method, StatusCode};
use serde_json::Value;
use tempfile::TempDir;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{self, Message as WsMessage};
use yrs::sync::awareness::AwarenessUpdateEntry;
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

pub const PASSWORD: &str = "correct horse";

pub fn password_hash() -> &'static str {
    static HASH: OnceLock<String> = OnceLock::new();
    HASH.get_or_init(|| accounts::hash_password(PASSWORD).unwrap())
}

pub struct TestServer {
    pub addr: String,
    pub state: AppState,
    pub dir: TempDir,
    http: reqwest::Client,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl TestServer {
    pub async fn start() -> Self {
        Self::start_with(Config {
            web: false,
            ..Config::default()
        })
        .await
    }

    pub async fn start_with(config: Config) -> Self {
        Self::start_in(tempfile::tempdir().unwrap(), config).await
    }

    pub async fn start_in(dir: TempDir, config: Config) -> Self {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let config = Config {
            listen: addr.clone(),
            ..config
        };
        let state = State::open(dir.path(), config).unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let task = tokio::spawn(folio_server::serve(listener, state.clone(), async {
            let _ = stopped.await;
        }));
        Self {
            addr,
            state,
            dir,
            http: reqwest::Client::new(),
            stop: Some(stop),
            task: Some(tokio::spawn(async move {
                task.await.unwrap().unwrap();
            })),
        }
    }

    pub async fn stop(mut self) -> TempDir {
        let _ = self.stop.take().unwrap().send(());
        tokio::time::timeout(Duration::from_secs(10), self.task.take().unwrap())
            .await
            .expect("the server stops")
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::mem::replace(&mut self.dir, dir)
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub fn data(&self) -> &Path {
        self.dir.path()
    }

    pub fn user(&self, username: &str) -> (String, String) {
        self.state
            .db
            .with(|c| {
                let user = accounts::insert_user(c, username, username, password_hash()).unwrap();
                let token = auth::create_session(c, &user.id, None, 86_400_000)?;
                Ok::<_, rusqlite::Error>((user.id, token))
            })
            .unwrap()
    }

    pub fn workspace(&self, owner: &str, members: &[(&str, folio_protocol::api::Role)]) -> String {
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

    pub async fn api(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req = self
            .http
            .request(method, self.url(&format!("/api/v1{path}")));
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        if let Some(body) = body {
            req = req.json(&body);
        }
        let res = req.send().await.unwrap();
        let status = res.status();
        let text = res.text().await.unwrap();
        let value = if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        (status, value)
    }

    pub async fn raw(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Vec<u8>,
    ) -> reqwest::Response {
        let mut req = self
            .http
            .request(method, self.url(&format!("/api/v1{path}")))
            .body(body);
        if let Some(token) = token {
            req = req.bearer_auth(token);
        }
        req.send().await.unwrap()
    }

    pub fn sync_url(&self) -> String {
        format!("ws://{}/api/v1/sync", self.addr)
    }

    pub async fn connect(&self, token: &str) -> SyncClient {
        SyncClient::connect(&self.sync_url(), Some(token))
            .await
            .expect("the socket opens")
    }
}

pub struct SyncClient {
    out: mpsc::UnboundedSender<WsMessage>,
    incoming: mpsc::UnboundedReceiver<Frame>,
    pub docs: HashMap<String, Doc>,
    pub denied: Vec<(String, String)>,
    pub saved: usize,
    pub presence: HashMap<String, HashMap<u64, String>>,
    pub closed: bool,
}

impl SyncClient {
    pub async fn connect(url: &str, token: Option<&str>) -> Result<Self, tungstenite::Error> {
        let mut request = url.into_client_request()?;
        if let Some(token) = token {
            request
                .headers_mut()
                .insert("authorization", format!("Bearer {token}").parse().unwrap());
        }
        let (socket, _) = tokio_tungstenite::connect_async(request).await?;
        let (mut sink, mut stream) = socket.split();
        let (out, mut outgoing) = mpsc::unbounded_channel::<WsMessage>();
        let (deliver, incoming) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            while let Some(message) = outgoing.recv().await {
                if sink.send(message).await.is_err() {
                    break;
                }
            }
            let _ = sink.close().await;
        });
        tokio::spawn(async move {
            while let Some(Ok(message)) = stream.next().await {
                if let WsMessage::Binary(bytes) = message {
                    let frame = Frame::decode(&bytes).expect("the server sends valid frames");
                    if deliver.send(frame).is_err() {
                        break;
                    }
                }
            }
        });
        Ok(Self {
            out,
            incoming,
            docs: HashMap::new(),
            denied: Vec::new(),
            saved: 0,
            presence: HashMap::new(),
            closed: false,
        })
    }

    pub fn doc(&mut self, name: &str) -> &Doc {
        self.docs.entry(name.to_owned()).or_default()
    }

    pub fn send(&self, frame: Frame) {
        let _ = self.out.send(WsMessage::Binary(frame.encode().into()));
    }

    pub fn close(&self) {
        let _ = self.out.send(WsMessage::Close(None));
    }

    pub fn subscribe(&mut self, name: &str) {
        let sv = self.doc(name).transact().state_vector();
        self.send(Frame::new(name, Message::Sync(SyncMessage::SyncStep1(sv))));
    }

    pub fn insert(&mut self, name: &str, at: u32, s: &str) {
        let update = local_insert(self.doc(name), at, s);
        self.send(Frame::new(name, Message::Sync(SyncMessage::Update(update))));
    }

    pub fn insert_offline(&mut self, name: &str, at: u32, s: &str) {
        local_insert(self.doc(name), at, s);
    }

    pub fn text(&self, name: &str) -> String {
        self.docs.get(name).map(text_of).unwrap_or_default()
    }

    pub fn set_presence(&self, name: &str, client: u64, clock: u32, json: &str) {
        let update = folio_protocol::AwarenessUpdate {
            clients: [(
                yrs::block::ClientID::new(client),
                AwarenessUpdateEntry {
                    clock,
                    json: json.into(),
                },
            )]
            .into(),
        };
        self.send(Frame::new(name, Message::Awareness(update)));
    }

    pub async fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        while !done(self) {
            match tokio::time::timeout_at(deadline, self.incoming.recv()).await {
                Ok(Some(frame)) => self.handle(frame),
                Ok(None) => {
                    self.closed = true;
                    assert!(done(self), "the socket closed before: {what}");
                    return;
                }
                Err(_) => panic!("timed out waiting for: {what}"),
            }
        }
    }

    pub async fn settle(&mut self, quiet: Duration) {
        loop {
            match tokio::time::timeout(quiet, self.incoming.recv()).await {
                Ok(Some(frame)) => self.handle(frame),
                Ok(None) => {
                    self.closed = true;
                    return;
                }
                Err(_) => return,
            }
        }
    }

    fn handle(&mut self, frame: Frame) {
        let name = frame.doc.clone();
        match frame.message {
            Message::Sync(SyncMessage::SyncStep1(sv)) => {
                let diff = self.doc(&name).transact().encode_state_as_update_v1(&sv);
                self.send(Frame::new(
                    name,
                    Message::Sync(SyncMessage::SyncStep2(diff)),
                ));
            }
            Message::Sync(SyncMessage::SyncStep2(update) | SyncMessage::Update(update)) => {
                self.doc(&name)
                    .transact_mut()
                    .apply_update(Update::decode_v1(&update).unwrap())
                    .unwrap();
            }
            Message::Auth(Some(reason)) => self.denied.push((name, reason)),
            Message::Custom(MSG_SAVED, _) => self.saved += 1,
            Message::Awareness(update) => {
                let states = self.presence.entry(name).or_default();
                for (id, entry) in update.clients {
                    if &*entry.json == "null" {
                        states.remove(&id.get());
                    } else {
                        states.insert(id.get(), entry.json.to_string());
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn local_insert(doc: &Doc, at: u32, s: &str) -> Vec<u8> {
    let text = doc.get_or_insert_text("content");
    let before = doc.transact().state_vector();
    text.insert(&mut doc.transact_mut(), at, s);
    doc.transact().encode_state_as_update_v1(&before)
}

pub fn text_of(doc: &Doc) -> String {
    doc.get_or_insert_text("content")
        .get_string(&doc.transact())
}

pub fn empty_sv() -> StateVector {
    StateVector::default()
}
