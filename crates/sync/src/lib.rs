//! Folio client sync engine: one WebSocket per server, offline queue, presence.
//!
//! Built in Phase 8. Like `folio-core`, this crate must never depend on Tauri
//! or desktop-only crates so it can be reused by the Android app later.

pub use folio_protocol::PROTOCOL_VERSION;
