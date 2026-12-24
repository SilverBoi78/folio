use rusqlite::ErrorCode;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", describe_database(.0))]
    Database(#[from] rusqlite::Error),

    #[error("the notes database couldn't be updated to this version of Folio ({0})")]
    Migration(#[from] rusqlite_migration::Error),

    #[error("document id must not be empty")]
    EmptyDocId,

    #[error("a change couldn't be read, so it wasn't saved ({0})")]
    InvalidUpdate(String),

    #[error("invalid state vector: {0}")]
    InvalidStateVector(String),

    #[error("{}", crate::fsutil::describe_io(.0))]
    Io(#[from] std::io::Error),

    #[error("only PNG, JPEG, GIF, WebP and AVIF images can be attached")]
    UnsupportedAttachment,

    #[error("attachments can be at most {} MB", .0 / (1024 * 1024))]
    AttachmentTooLarge(usize),

    #[error("invalid attachment id")]
    InvalidAttachmentId,

    #[error("there are no pages to copy")]
    NothingToCopy,

    #[error("the page you chose to put them in isn't there anymore")]
    NoSuchPlace,
}

impl Error {
    pub fn is_damage(&self) -> bool {
        matches!(self, Error::Database(e) if is_damage(e))
    }
}

pub(crate) fn is_damage(e: &rusqlite::Error) -> bool {
    matches!(
        e.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

fn describe_database(e: &rusqlite::Error) -> String {
    match e.sqlite_error_code() {
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
            "the notes database is busy. Is Folio open twice? Close the other copy and try again"
                .into()
        }
        Some(ErrorCode::DiskFull) => "the disk is full. Free up some space and try again".into(),
        Some(ErrorCode::ReadOnly | ErrorCode::PermissionDenied | ErrorCode::CannotOpen) => {
            "Folio can't write to its data folder. Check the folder's permissions".into()
        }
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => {
            "the notes database is damaged. Restart Folio and it will repair it".into()
        }
        Some(ErrorCode::SystemIoFailure) => {
            "the disk couldn't be read or written. Check that the drive is still connected".into()
        }
        _ => format!("the notes database reported a problem ({e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sqlite(code: i32) -> Error {
        Error::Database(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(code),
            None,
        ))
    }

    #[test]
    fn database_errors_say_what_to_do() {
        assert!(
            sqlite(rusqlite::ffi::SQLITE_FULL)
                .to_string()
                .starts_with("the disk is full")
        );
        assert!(
            sqlite(rusqlite::ffi::SQLITE_BUSY)
                .to_string()
                .contains("Is Folio open twice?")
        );
        let corrupt = sqlite(rusqlite::ffi::SQLITE_CORRUPT);
        assert!(corrupt.is_damage());
        assert!(corrupt.to_string().contains("repair"));
        assert!(!sqlite(rusqlite::ffi::SQLITE_BUSY).is_damage());
    }
}
