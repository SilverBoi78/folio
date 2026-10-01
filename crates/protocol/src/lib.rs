//! Wire types and version constants shared by the Folio client and server.
//!
//! The sync protocol stays Yjs-wire-compatible (see PLAN.md, future-proofing rule 3),
//! so message types are added here in Phase 7 alongside the server.

/// Version of the client/server sync protocol. Bump on any breaking wire change.
pub const PROTOCOL_VERSION: u32 = 1;

/// Path prefix for every HTTP and WebSocket route the server exposes.
pub const API_PREFIX: &str = "/api/v1";
