#[cfg(not(target_family = "wasm"))]
mod native;
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
pub use native::Shared;
#[cfg(not(target_family = "wasm"))]
pub(crate) use native::*;
#[cfg(target_family = "wasm")]
pub use web::Shared;
#[cfg(target_family = "wasm")]
pub(crate) use web::*;

use tokio::sync::mpsc::{Receiver, UnboundedSender};

#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) enum Incoming {
    Frame(Vec<u8>),
    Alive,
    Closed(String),
}

pub(crate) struct Socket {
    pub out: UnboundedSender<Vec<u8>>,
    pub incoming: Receiver<Incoming>,
    pub finished: Finished,
}

#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub(crate) enum Refused {
    SignedOut,
    Failed(String),
}
