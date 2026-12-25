mod address;
pub mod api;
mod attachments;
mod engine;
mod platform;
#[cfg(not(target_family = "wasm"))]
pub mod releases;
#[cfg(not(target_family = "wasm"))]
pub mod tls;

use std::sync::{Arc, Mutex};

pub use address::{normalize_server, parse_invite, split_pin, websocket_url};
pub use api::Client;
pub use engine::{Engine, Event, Host, State, Status, Target};

pub const SYNC_ORIGIN: &str = "folio-sync";

pub type SharedHub = Arc<Mutex<folio_core::DocHub>>;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    BadAddress(String),
    #[error("{0}")]
    Network(String),
    #[error("{message}")]
    Api {
        status: u16,
        code: String,
        message: String,
    },
    #[error(
        "This server speaks a different version of Folio's protocol ({0}). Update Folio or the server so they match."
    )]
    Incompatible(u32),
    #[error(transparent)]
    Core(#[from] folio_core::Error),
}

impl Error {
    pub fn is_unauthorized(&self) -> bool {
        matches!(self, Error::Api { status: 401, .. })
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            Error::Api { code, .. } => Some(code),
            _ => None,
        }
    }
}

#[cfg(not(target_family = "wasm"))]
pub fn install_crypto() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}
