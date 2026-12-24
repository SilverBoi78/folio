use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let tmp = parent.join(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        crate::ids::new_id()
    ));
    let written = (|| {
        {
            let mut file = File::create(&tmp)?;
            file.write_all(bytes)?;
            file.sync_all()?;
        }
        fs::rename(&tmp, path)?;
        sync_dir(parent)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(unix)]
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
pub fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

pub fn describe_io(e: &io::Error) -> String {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => "the file or folder isn't there anymore".into(),
        PermissionDenied | ReadOnlyFilesystem => {
            "Folio isn't allowed to write there. Check the folder's permissions".into()
        }
        StorageFull | QuotaExceeded => "the disk is full. Free up some space and try again".into(),
        AlreadyExists => "a file with that name is already there".into(),
        IsADirectory => "a folder is in the way where a file should go".into(),
        NotADirectory => "a file is in the way where a folder should go".into(),
        DirectoryNotEmpty => "the folder isn't empty".into(),
        ResourceBusy => "another program is using the file. Close it and try again".into(),
        FileTooLarge => "the file is too large".into(),
        _ => format!("a file couldn't be read or written ({e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_replace_the_file_and_leave_no_temp_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["state.json"]);
    }

    #[test]
    fn a_failed_write_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("taken");
        fs::create_dir(&target).unwrap();
        fs::write(target.join("inside"), b"x").unwrap();
        assert!(write_atomic(&target, b"data").is_err());
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["taken"]);
    }

    #[test]
    fn io_errors_read_like_sentences() {
        let full = io::Error::new(io::ErrorKind::StorageFull, "No space left on device");
        assert_eq!(
            describe_io(&full),
            "the disk is full. Free up some space and try again"
        );
        let denied = io::Error::from(io::ErrorKind::PermissionDenied);
        assert!(describe_io(&denied).starts_with("Folio isn't allowed"));
    }
}
