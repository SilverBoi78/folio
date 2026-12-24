pub mod accounts;
pub mod attachments;
pub mod auth;
pub mod backup;
pub mod config;
pub mod db;
pub mod docs;
mod error;
pub mod invites;
pub mod lan;
pub mod people;
pub mod sync;
pub mod tls;
pub mod web;
pub mod workspaces;

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::{delete, get, patch, post};
use folio_core::AttachmentStore;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

pub use config::Config;
pub use db::Db;
pub use error::{ApiError, Error, Result};
pub use sync::Hub;

pub const DATABASE_FILE: &str = "folio.db";
pub const ATTACHMENTS_DIR: &str = "attachments";

const PASSWORD_HASHES_AT_ONCE: usize = 2;

pub struct State {
    pub config: Config,
    pub db: Db,
    pub attachments: Arc<AttachmentStore>,
    pub hub: Hub,
    pub tls: Option<tls::Identity>,
    hashing: Semaphore,
    login_failures: Mutex<HashMap<auth::Guesser, (u32, Instant)>>,
}

pub type AppState = Arc<State>;

impl State {
    pub fn open(data_dir: &Path, config: Config) -> Result<AppState> {
        std::fs::create_dir_all(data_dir)?;
        let db = Db::open(data_dir.join(DATABASE_FILE))?;
        let attachments = AttachmentStore::open(data_dir.join(ATTACHMENTS_DIR))?;
        let tls = if config.self_signed_tls {
            Some(tls::load_or_create(data_dir)?)
        } else {
            None
        };
        Ok(Arc::new(Self {
            config,
            tls,
            db,
            attachments: Arc::new(attachments),
            hub: Hub::default(),
            hashing: Semaphore::new(PASSWORD_HASHES_AT_ONCE),
            login_failures: Mutex::new(HashMap::new()),
        }))
    }

    pub fn pin(&self) -> Option<&str> {
        self.tls.as_ref().map(|identity| identity.pin.as_str())
    }

    pub fn link(&self, path: &str) -> String {
        let base = self.config.base_url();
        match self.pin() {
            Some(pin) => format!("{base}{path}#pin={pin}"),
            None => format!("{base}{path}"),
        }
    }

    pub async fn hash_password(&self, password: String) -> Result<String> {
        let _permit = self
            .hashing
            .acquire()
            .await
            .map_err(|e| Error::Task(e.to_string()))?;
        tokio::task::spawn_blocking(move || accounts::hash_password(&password))
            .await
            .map_err(|e| Error::Task(e.to_string()))?
    }

    pub async fn verify_password(&self, hash: String, password: String) -> Result<bool> {
        let _permit = self
            .hashing
            .acquire()
            .await
            .map_err(|e| Error::Task(e.to_string()))?;
        tokio::task::spawn_blocking(move || accounts::verify_password(&hash, &password))
            .await
            .map_err(|e| Error::Task(e.to_string()))
    }
}

pub fn router(state: AppState) -> Router {
    use folio_protocol::API_PREFIX as API;
    Router::new()
        .route(&format!("{API}/server"), get(auth::server_info))
        .route(&format!("{API}/signup"), post(auth::signup))
        .route(&format!("{API}/login"), post(auth::login))
        .route(&format!("{API}/logout"), post(auth::logout))
        .route(
            &format!("{API}/me"),
            get(auth::me).delete(people::delete_me),
        )
        .route(&format!("{API}/me/password"), post(people::change_password))
        .route(
            &format!("{API}/me/device-link"),
            post(people::create_device_link),
        )
        .route(&format!("{API}/me/devices"), get(people::list_devices))
        .route(
            &format!("{API}/me/devices/{{id}}"),
            delete(people::sign_out_device),
        )
        .route(&format!("{API}/people"), get(people::list_people))
        .route(
            &format!("{API}/people/invites"),
            post(people::invite_person),
        )
        .route(
            &format!("{API}/people/{{id}}"),
            patch(people::change_person).delete(people::remove_person),
        )
        .route(
            &format!("{API}/people/{{id}}/reset"),
            post(people::create_reset_link),
        )
        .route(
            &format!("{API}/workspaces"),
            post(workspaces::create_workspace),
        )
        .route(
            &format!("{API}/workspaces/{{id}}"),
            get(workspaces::get_workspace)
                .patch(workspaces::rename_workspace)
                .delete(workspaces::delete_workspace),
        )
        .route(
            &format!("{API}/workspaces/{{id}}/members"),
            get(workspaces::list_members),
        )
        .route(
            &format!("{API}/workspaces/{{id}}/members/{{user}}"),
            patch(workspaces::set_role).delete(workspaces::remove_member),
        )
        .route(
            &format!("{API}/workspaces/{{id}}/invites"),
            get(invites::list_invites).post(invites::create_invite),
        )
        .route(
            &format!("{API}/workspaces/{{id}}/invites/{{invite}}"),
            delete(invites::revoke_invite),
        )
        .route(
            &format!("{API}/workspaces/{{id}}/attachments/{{hash}}"),
            get(attachments::get_attachment)
                .put(attachments::put_attachment)
                .layer(DefaultBodyLimit::max(attachments::BODY_LIMIT)),
        )
        .route(
            &format!("{API}/invites/{{code}}"),
            get(invites::invite_info),
        )
        .route(
            &format!("{API}/invites/{{code}}/accept"),
            post(invites::accept_invite),
        )
        .route(folio_protocol::SYNC_PATH, get(sync::sync_socket))
        .route("/invite/{code}", get(invites::invite_page))
        .fallback(web::page_or_file)
        .layer(axum::middleware::from_fn(web::note_caller))
        .with_state(state)
}

pub async fn serve(
    listener: TcpListener,
    state: AppState,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    match state.tls.as_ref().map(|identity| identity.config.clone()) {
        Some(config) => serve_on(tls::TlsListener::new(listener, config)?, state, shutdown).await,
        None => serve_on(listener, state, shutdown).await,
    }
}

async fn serve_on<L>(
    listener: L,
    state: AppState,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()>
where
    L: axum::serve::Listener,
    L::Addr: std::fmt::Debug,
    web::Peer: for<'a> axum::extract::connect_info::Connected<axum::serve::IncomingStream<'a, L>>,
{
    let hub_state = state.clone();
    let app = router(state).into_make_service_with_connect_info::<web::Peer>();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.await;
            hub_state.hub.shutdown();
        })
        .await
}
