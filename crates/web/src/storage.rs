use folio_core::{AttachmentStore, DocStore};
use rusqlite::Connection;
use sqlite_wasm_rs::WasmOsCallback;
use sqlite_wasm_vfs::sahpool::{OpfsSAHPoolCfgBuilder, OpfsSAHPoolUtil, install};
use wasm_bindgen::JsValue;

use crate::fail;

const FILES_PER_DATABASE: u32 = 3;
const SPARE_FILES: u32 = 6;
const IMAGES: &str = "images.db";

pub struct Storage {
    pool: Option<OpfsSAHPoolUtil>,
}

impl Storage {
    pub async fn open(folder: Option<&str>) -> Result<Self, JsValue> {
        let Some(folder) = folder else {
            return Ok(Self { pool: None });
        };
        let config = OpfsSAHPoolCfgBuilder::new()
            .vfs_name("folio")
            .directory(folder)
            .build();
        let pool = install::<WasmOsCallback>(&config, true)
            .await
            .map_err(fail)?;
        Ok(Self { pool: Some(pool) })
    }

    pub fn is_kept(&self) -> bool {
        self.pool.is_some()
    }

    pub async fn make_room(&self, workspaces: usize) -> Result<(), JsValue> {
        match &self.pool {
            Some(pool) => pool
                .reserve_minimum_capacity(
                    (workspaces as u32 + 1) * FILES_PER_DATABASE + SPARE_FILES,
                )
                .await
                .map_err(fail),
            None => Ok(()),
        }
    }

    pub fn workspace(&self, id: &str) -> folio_core::Result<DocStore> {
        if self.is_kept() {
            DocStore::open_exclusive(Connection::open(format!("{id}.db"))?)
        } else {
            DocStore::open_in_memory()
        }
    }

    pub fn images(&self) -> folio_core::Result<AttachmentStore> {
        if !self.is_kept() {
            return Self::images_in_memory();
        }
        let conn = Connection::open(IMAGES)?;
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        AttachmentStore::in_database(conn)
    }

    pub fn images_in_memory() -> folio_core::Result<AttachmentStore> {
        AttachmentStore::in_database(Connection::open_in_memory()?)
    }

    pub fn forget(&self, id: &str) {
        if let Some(pool) = &self.pool {
            for suffix in ["", "-wal", "-journal"] {
                let _ = pool.delete_db(&format!("{id}.db{suffix}"));
            }
        }
    }
}
