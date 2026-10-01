pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("database migration failed: {0}")]
    Migration(#[from] rusqlite_migration::Error),

    #[error("document id must not be empty")]
    EmptyDocId,

    #[error("invalid document update: {0}")]
    InvalidUpdate(String),

    #[error("invalid state vector: {0}")]
    InvalidStateVector(String),

    #[error("file error: {0}")]
    Io(#[from] std::io::Error),

    #[error("only PNG, JPEG, GIF, WebP and AVIF images can be attached")]
    UnsupportedAttachment,

    #[error("attachments can be at most {} MB", .0 / (1024 * 1024))]
    AttachmentTooLarge(usize),

    #[error("invalid attachment id")]
    InvalidAttachmentId,
}
