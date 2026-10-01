//! Self-hosted Folio sync server. Built in Phase 7.

use folio_protocol::{API_PREFIX, PROTOCOL_VERSION};

fn main() {
    println!(
        "folio-server {} (protocol v{PROTOCOL_VERSION}, API {API_PREFIX}). The server arrives in Phase 7.",
        env!("CARGO_PKG_VERSION"),
    );
}
