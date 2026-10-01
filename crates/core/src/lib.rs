//! Folio core: documents, storage and (in later phases) indexing, search and Markdown.
//!
//! This crate must never depend on Tauri or desktop-only crates (PLAN.md,
//! future-proofing rule 1) so it can run inside the Android app later.

pub mod attachments;
mod error;
pub mod hub;
pub mod ids;
pub mod store;

pub use attachments::AttachmentStore;
pub use error::{Error, Result};
pub use hub::DocHub;
pub use store::DocStore;
