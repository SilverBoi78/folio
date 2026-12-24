use std::fs::{self, File};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::write::GzEncoder;
use folio_core::{ids, time};
use rusqlite::Connection;

use crate::config::CONFIG_FILE;
use crate::{ATTACHMENTS_DIR, DATABASE_FILE, Error, Result};

pub fn backup(data_dir: &Path, out_dir: &Path) -> Result<PathBuf> {
    let db_path = data_dir.join(DATABASE_FILE);
    if !db_path.exists() {
        return Err(Error::Config(format!(
            "there is no Folio database at {}",
            db_path.display()
        )));
    }
    fs::create_dir_all(out_dir)?;
    let stamp = time::format_iso(time::now_ms())
        .replace(['-', ':'], "")
        .replace('T', "-")
        .trim_end_matches('Z')
        .to_owned();
    let target = out_dir.join(format!("folio-backup-{stamp}.tar.gz"));
    let scratch = out_dir.join(format!(".folio-backup-{}", ids::new_id()));
    fs::create_dir(&scratch)?;
    let result = write_archive(data_dir, &db_path, &scratch, &target);
    let _ = fs::remove_dir_all(&scratch);
    result.map(|()| target)
}

fn write_archive(data_dir: &Path, db_path: &Path, scratch: &Path, target: &Path) -> Result<()> {
    let copy = scratch.join(DATABASE_FILE);
    let conn = Connection::open(db_path)?;
    conn.busy_timeout(std::time::Duration::from_secs(30))?;
    conn.execute("VACUUM INTO ?1", [copy.to_string_lossy()])?;
    drop(conn);

    let partial = target.with_extension("partial");
    let file = File::create(&partial)?;
    let mut tar = tar::Builder::new(GzEncoder::new(file, Compression::default()));
    tar.append_path_with_name(&copy, DATABASE_FILE)?;
    let config = data_dir.join(CONFIG_FILE);
    if config.exists() {
        tar.append_path_with_name(&config, CONFIG_FILE)?;
    }
    for name in [crate::tls::CERT_FILE, crate::tls::KEY_FILE] {
        let file = data_dir.join(crate::tls::TLS_DIR).join(name);
        if file.exists() {
            tar.append_path_with_name(&file, format!("{}/{name}", crate::tls::TLS_DIR))?;
        }
    }
    let attachments = data_dir.join(ATTACHMENTS_DIR);
    if attachments.is_dir() {
        append_attachments(&mut tar, &attachments)?;
    }
    tar.into_inner()?.finish()?.sync_all()?;
    fs::rename(&partial, target)?;
    Ok(())
}

fn append_attachments<W: std::io::Write>(tar: &mut tar::Builder<W>, dir: &Path) -> Result<()> {
    tar.append_dir(ATTACHMENTS_DIR, dir)?;
    for shard in fs::read_dir(dir)? {
        let shard = shard?;
        if !shard.file_type()?.is_dir() {
            continue;
        }
        let shard_name = format!("{ATTACHMENTS_DIR}/{}", shard.file_name().to_string_lossy());
        tar.append_dir(&shard_name, shard.path())?;
        for entry in fs::read_dir(shard.path())? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_file() && !name.ends_with(".tmp") {
                tar.append_path_with_name(entry.path(), format!("{shard_name}/{name}"))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use flate2::read::GzDecoder;

    #[test]
    fn backups_hold_the_database_config_certificate_and_attachments() {
        let data = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let db = Db::open(data.path().join(DATABASE_FILE)).unwrap();
        db.with(|c| c.execute("INSERT INTO workspaces VALUES ('ws', 'Kept', 0)", []))
            .unwrap();
        fs::write(data.path().join(CONFIG_FILE), "open_signup = true\n").unwrap();
        let identity = crate::tls::load_or_create(data.path()).unwrap();
        let files = folio_core::AttachmentStore::open(data.path().join(ATTACHMENTS_DIR)).unwrap();
        let png = files.put(b"\x89PNG\r\n\x1a\nimage bytes").unwrap();
        fs::write(files.file(&png.id).unwrap().with_file_name("junk.tmp"), "x").unwrap();

        let archive = backup(data.path(), out.path()).unwrap();
        assert!(
            archive
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("folio-backup-")
        );
        let leftovers: Vec<_> = fs::read_dir(out.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "only the archive is left behind");

        let restored = tempfile::tempdir().unwrap();
        tar::Archive::new(GzDecoder::new(File::open(&archive).unwrap()))
            .unpack(restored.path())
            .unwrap();
        let db = Db::open(restored.path().join(DATABASE_FILE)).unwrap();
        let name: String = db
            .with(|c| c.query_row("SELECT name FROM workspaces", [], |r| r.get(0)))
            .unwrap();
        assert_eq!(name, "Kept");
        assert!(restored.path().join(CONFIG_FILE).exists());
        assert_eq!(
            crate::tls::load_or_create(restored.path()).unwrap().pin,
            identity.pin
        );
        let restored_files =
            folio_core::AttachmentStore::open(restored.path().join(ATTACHMENTS_DIR)).unwrap();
        assert!(restored_files.get(&png.id).unwrap().is_some());
        assert!(
            !restored
                .path()
                .join(ATTACHMENTS_DIR)
                .join(&png.id[..2])
                .join("junk.tmp")
                .exists()
        );
    }

    #[test]
    fn backing_up_nothing_is_an_error() {
        let data = tempfile::tempdir().unwrap();
        assert!(backup(data.path(), &data.path().join("out")).is_err());
    }
}
