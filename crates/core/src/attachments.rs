//! Content-addressed attachments (images pasted or dropped into pages).
//!
//! Each file is stored once, named by the BLAKE3 hash of its bytes, under
//! `<dir>/<first two hex chars>/<hash>`. Pages refer to attachments by that
//! hash, so the same image pasted twice takes the space of one.
//!
//! Only common raster image formats are accepted. The type is detected from
//! the file's own bytes rather than trusting a name or a declared MIME type,
//! so the store never serves something it did not check.

use std::fs;
use std::path::{Path, PathBuf};

use crate::{Error, Result};

/// The largest attachment accepted, in bytes.
pub const MAX_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    /// Lowercase hex BLAKE3 hash of the content. Also the attachment's id.
    pub id: String,
    pub mime: &'static str,
    pub size: usize,
}

pub struct AttachmentStore {
    dir: PathBuf,
}

impl AttachmentStore {
    /// Uses (and creates if needed) `dir` for attachment files.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Self> {
        let dir = dir.into();
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    /// Stores `bytes` and returns its id. Storing the same bytes again is a no-op.
    pub fn put(&self, bytes: &[u8]) -> Result<Attachment> {
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(Error::AttachmentTooLarge(MAX_ATTACHMENT_BYTES));
        }
        let mime = sniff_image(bytes).ok_or(Error::UnsupportedAttachment)?;
        let id = blake3::hash(bytes).to_hex().to_string();
        let path = self.path_of(&id);
        if !path.exists() {
            let parent = path.parent().expect("attachment paths have a parent");
            fs::create_dir_all(parent)?;
            // Write to a temporary name first so a crash never leaves a half
            // file under the final, trusted name.
            let tmp = parent.join(format!("{id}.{}.tmp", crate::ids::new_id()));
            fs::write(&tmp, bytes)?;
            fs::rename(&tmp, &path)?;
        }
        Ok(Attachment {
            id,
            mime,
            size: bytes.len(),
        })
    }

    /// The bytes and MIME type of an attachment, or `None` if it isn't stored.
    pub fn get(&self, id: &str) -> Result<Option<(Vec<u8>, &'static str)>> {
        check_id(id)?;
        let bytes = match fs::read(self.path_of(id)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mime = sniff_image(&bytes).ok_or(Error::UnsupportedAttachment)?;
        Ok(Some((bytes, mime)))
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path_of(&self, id: &str) -> PathBuf {
        self.dir.join(&id[..2]).join(id)
    }
}

/// Ids are 64 lowercase hex characters, which also keeps them from ever
/// naming a path outside the attachments folder.
fn check_id(id: &str) -> Result<()> {
    let ok = id.len() == 64 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidAttachmentId)
    }
}

/// Detects PNG, JPEG, GIF, WebP and AVIF from their leading bytes.
pub fn sniff_image(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else if bytes.len() >= 12
        && &bytes[4..8] == b"ftyp"
        && matches!(&bytes[8..12], b"avif" | b"avis")
    {
        Some("image/avif")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a png, but the header is right";

    fn store() -> (tempfile::TempDir, AttachmentStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = AttachmentStore::open(dir.path().join("attachments")).unwrap();
        (dir, store)
    }

    #[test]
    fn put_then_get_round_trips() {
        let (_dir, store) = store();
        let a = store.put(PNG).unwrap();
        assert_eq!(a.mime, "image/png");
        assert_eq!(a.size, PNG.len());
        assert_eq!(a.id, blake3::hash(PNG).to_hex().to_string());

        let (bytes, mime) = store.get(&a.id).unwrap().unwrap();
        assert_eq!(bytes, PNG);
        assert_eq!(mime, "image/png");
    }

    #[test]
    fn identical_content_is_stored_once() {
        let (_dir, store) = store();
        let a = store.put(PNG).unwrap();
        let b = store.put(PNG).unwrap();
        assert_eq!(a, b);
        let files = fs::read_dir(store.dir().join(&a.id[..2])).unwrap().count();
        assert_eq!(files, 1, "no temp files or duplicates are left behind");
    }

    #[test]
    fn rejects_non_images_and_oversized_files() {
        let (_dir, store) = store();
        assert!(matches!(
            store.put(b"<svg onload=alert(1)>"),
            Err(Error::UnsupportedAttachment)
        ));
        let huge = vec![0u8; MAX_ATTACHMENT_BYTES + 1];
        assert!(matches!(
            store.put(&huge),
            Err(Error::AttachmentTooLarge(_))
        ));
    }

    #[test]
    fn rejects_ids_that_are_not_hashes() {
        let (_dir, store) = store();
        for bad in ["../../etc/passwd", "", "ABCDEF", &"g".repeat(64)] {
            assert!(
                matches!(store.get(bad), Err(Error::InvalidAttachmentId)),
                "{bad}"
            );
        }
        assert_eq!(store.get(&"0".repeat(64)).unwrap(), None);
    }

    #[test]
    fn sniffs_supported_formats() {
        assert_eq!(sniff_image(&[0xff, 0xd8, 0xff, 0xe0]), Some("image/jpeg"));
        assert_eq!(sniff_image(b"GIF89a...."), Some("image/gif"));
        assert_eq!(sniff_image(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff_image(b"\0\0\0\x1cftypavif"), Some("image/avif"));
        assert_eq!(sniff_image(b"plain text"), None);
    }
}
