use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use rusqlite_migration::{M, Migrations};
use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

use crate::database::{self, DbRow, Query};
use crate::index::{self, Backlink, SearchHit, TagCount, TaskEntry};
use crate::{Error, Result};

const MIGRATION_LIST: &[M<'static>] = &[
    M::up(include_str!("../migrations/0001_docs.sql")),
    M::up(include_str!("../migrations/0002_settings.sql")),
    M::up(include_str!("../migrations/0003_index.sql")),
    M::up(include_str!("../migrations/0004_databases.sql")),
    M::up(include_str!("../migrations/0005_tasks.sql")),
];
const MIGRATIONS: Migrations<'static> = Migrations::from_slice(MIGRATION_LIST);

pub const DEFAULT_COMPACT_THRESHOLD: usize = 200;

const LOCAL_WORKSPACE_KEY: &str = "local_workspace_id";
pub(crate) const INDEX_VERSION_KEY: &str = "index_version";
const INDEX_VERSION: &str = "3";

pub struct DocStore {
    conn: Connection,
}

impl DocStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        MIGRATIONS.to_latest(&mut conn)?;
        let mut store = Self { conn };
        if store.setting(INDEX_VERSION_KEY)?.as_deref() != Some(INDEX_VERSION) {
            store.reset_index()?;
            store.set_setting(INDEX_VERSION_KEY, INDEX_VERSION)?;
        }
        Ok(store)
    }

    pub fn exists(&self, doc_id: &str) -> Result<bool> {
        check_id(doc_id)?;
        let found = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM docs WHERE id = ?1)
                     OR EXISTS(SELECT 1 FROM doc_updates WHERE doc_id = ?1)",
            [doc_id],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    pub fn load(&self, doc_id: &str) -> Result<Doc> {
        check_id(doc_id)?;
        load_doc(&self.conn, doc_id).map(|(doc, _)| doc)
    }

    pub fn encode_state(&self, doc_id: &str) -> Result<Vec<u8>> {
        let doc = self.load(doc_id)?;
        let txn = doc.transact();
        Ok(txn.encode_state_as_update_v1(&StateVector::default()))
    }

    pub fn encode_diff(&self, doc_id: &str, state_vector: &[u8]) -> Result<Vec<u8>> {
        let sv = StateVector::decode_v1(state_vector)
            .map_err(|e| Error::InvalidStateVector(e.to_string()))?;
        let doc = self.load(doc_id)?;
        let txn = doc.transact();
        Ok(txn.encode_state_as_update_v1(&sv))
    }

    pub fn apply_update(&self, doc_id: &str, update: &[u8]) -> Result<()> {
        check_id(doc_id)?;
        Update::decode_v1(update).map_err(|e| Error::InvalidUpdate(e.to_string()))?;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO doc_updates (doc_id, data, created_at) VALUES (?1, ?2, ?3)",
            params![doc_id, update, now_ms()],
        )?;
        index::enqueue(&tx, doc_id)?;
        tx.commit()?;
        Ok(())
    }

    pub fn pending_updates(&self, doc_id: &str) -> Result<usize> {
        check_id(doc_id)?;
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM doc_updates WHERE doc_id = ?1",
            [doc_id],
            |row| row.get(0),
        )?;
        Ok(n as usize)
    }

    pub fn compact(&mut self, doc_id: &str) -> Result<()> {
        check_id(doc_id)?;
        let tx = self.conn.transaction()?;
        compact_in(&tx, doc_id)?;
        tx.commit()?;
        Ok(())
    }

    pub fn compact_if_needed(&mut self, doc_id: &str, threshold: usize) -> Result<bool> {
        if self.pending_updates(doc_id)? < threshold {
            return Ok(false);
        }
        self.compact(doc_id)?;
        Ok(true)
    }

    pub fn delete(&mut self, doc_id: &str) -> Result<()> {
        check_id(doc_id)?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM docs WHERE id = ?1", [doc_id])?;
        tx.execute("DELETE FROM doc_updates WHERE doc_id = ?1", [doc_id])?;
        index::remove_doc(&tx, doc_id)?;
        tx.commit()?;
        Ok(())
    }

    pub fn index_doc(&mut self, doc_id: &str) -> Result<()> {
        check_id(doc_id)?;
        let doc = self.load(doc_id)?;
        let tx = self.conn.transaction()?;
        index::index_doc(&tx, doc_id, &doc)?;
        tx.commit()?;
        Ok(())
    }

    pub fn index_queue(&self) -> Result<Vec<String>> {
        index::queued(&self.conn)
    }

    pub fn reset_index(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        index::reset(&tx)?;
        tx.commit()?;
        Ok(())
    }

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        index::search(&self.conn, query, limit)
    }

    pub fn backlinks(&self, page_id: &str) -> Result<Vec<Backlink>> {
        index::backlinks(&self.conn, page_id)
    }

    pub fn tags(&self) -> Result<Vec<TagCount>> {
        index::tags(&self.conn)
    }

    pub fn pages_with_tag(&self, tag: &str) -> Result<Vec<String>> {
        index::pages_with_tag(&self.conn, tag)
    }

    pub fn tasks(&self) -> Result<Vec<TaskEntry>> {
        index::tasks(&self.conn)
    }

    pub fn edited_at(&self, doc_id: &str) -> Result<Option<i64>> {
        check_id(doc_id)?;
        let edited = self.conn.query_row(
            "SELECT MAX(t) FROM (
                 SELECT MAX(created_at) AS t FROM doc_updates WHERE doc_id = ?1
                 UNION ALL SELECT updated_at FROM docs WHERE id = ?1)",
            [doc_id],
            |row| row.get(0),
        )?;
        Ok(edited)
    }

    pub fn database_rows(&self, database_id: &str, query: &Query) -> Result<Vec<DbRow>> {
        check_id(database_id)?;
        database::rows(&self.conn, database_id, query)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        let value = self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(value)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn local_workspace_id(&self) -> Result<String> {
        if let Some(id) = self.setting(LOCAL_WORKSPACE_KEY)? {
            return Ok(id);
        }
        let id = crate::ids::new_id();
        self.set_setting(LOCAL_WORKSPACE_KEY, &id)?;
        Ok(id)
    }
}

fn check_id(doc_id: &str) -> Result<()> {
    if doc_id.trim().is_empty() {
        return Err(Error::EmptyDocId);
    }
    Ok(())
}

fn load_doc(conn: &Connection, doc_id: &str) -> Result<(Doc, Option<i64>)> {
    let snapshot: Option<Vec<u8>> = conn
        .query_row("SELECT snapshot FROM docs WHERE id = ?1", [doc_id], |row| {
            row.get(0)
        })
        .optional()?;

    let mut stmt =
        conn.prepare_cached("SELECT seq, data FROM doc_updates WHERE doc_id = ?1 ORDER BY seq")?;
    let rows = stmt.query_map([doc_id], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;

    let doc = Doc::new();
    let mut last_seq = None;
    {
        let mut txn = doc.transact_mut();
        if let Some(bytes) = snapshot {
            apply(&mut txn, &bytes)?;
        }
        for row in rows {
            let (seq, bytes) = row?;
            apply(&mut txn, &bytes)?;
            last_seq = Some(seq);
        }
    }
    Ok((doc, last_seq))
}

fn apply(txn: &mut yrs::TransactionMut<'_>, bytes: &[u8]) -> Result<()> {
    let update = Update::decode_v1(bytes).map_err(|e| Error::InvalidUpdate(e.to_string()))?;
    txn.apply_update(update)
        .map_err(|e| Error::InvalidUpdate(e.to_string()))
}

fn compact_in(tx: &Transaction<'_>, doc_id: &str) -> Result<()> {
    let (doc, last_seq) = load_doc(tx, doc_id)?;
    let Some(last_seq) = last_seq else {
        return Ok(());
    };
    let snapshot = doc
        .transact()
        .encode_state_as_update_v1(&StateVector::default());
    let edited: i64 = tx.query_row(
        "SELECT MAX(created_at) FROM doc_updates WHERE doc_id = ?1 AND seq <= ?2",
        params![doc_id, last_seq],
        |row| row.get(0),
    )?;
    tx.execute(
        "INSERT INTO docs (id, snapshot, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (id) DO UPDATE SET snapshot = excluded.snapshot,
             updated_at = MAX(docs.updated_at, excluded.updated_at)",
        params![doc_id, snapshot, edited],
    )?;
    tx.execute(
        "DELETE FROM doc_updates WHERE doc_id = ?1 AND seq <= ?2",
        params![doc_id, last_seq],
    )?;
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrs::updates::encoder::Encode;
    use yrs::{GetString, Text};

    const ID: &str = "0199a0c4-0000-7000-8000-000000000001";

    struct Client {
        doc: Doc,
    }

    impl Client {
        fn new() -> Self {
            Self { doc: Doc::new() }
        }

        fn insert(&self, index: u32, s: &str) -> Vec<u8> {
            let text = self.doc.get_or_insert_text("content");
            let before = self.doc.transact().state_vector();
            text.insert(&mut self.doc.transact_mut(), index, s);
            self.doc.transact().encode_state_as_update_v1(&before)
        }

        fn sync_from(&self, update: &[u8]) {
            self.doc
                .transact_mut()
                .apply_update(Update::decode_v1(update).unwrap())
                .unwrap();
        }
    }

    fn text_of(doc: &Doc) -> String {
        let text = doc.get_or_insert_text("content");
        text.get_string(&doc.transact())
    }

    #[test]
    fn unknown_doc_loads_empty() {
        let store = DocStore::open_in_memory().unwrap();
        assert!(!store.exists(ID).unwrap());
        assert_eq!(text_of(&store.load(ID).unwrap()), "");
    }

    #[test]
    fn updates_round_trip() {
        let store = DocStore::open_in_memory().unwrap();
        let client = Client::new();
        store.apply_update(ID, &client.insert(0, "Hello")).unwrap();
        store
            .apply_update(ID, &client.insert(5, ", world"))
            .unwrap();

        assert!(store.exists(ID).unwrap());
        assert_eq!(store.pending_updates(ID).unwrap(), 2);
        assert_eq!(text_of(&store.load(ID).unwrap()), "Hello, world");

        let fresh = Client::new();
        fresh.sync_from(&store.encode_state(ID).unwrap());
        assert_eq!(text_of(&fresh.doc), "Hello, world");
    }

    #[test]
    fn compaction_keeps_content_and_clears_the_log() {
        let mut store = DocStore::open_in_memory().unwrap();
        let client = Client::new();
        for (i, word) in ["one ", "two ", "three"].iter().enumerate() {
            let at = text_of(&client.doc).len() as u32;
            store.apply_update(ID, &client.insert(at, word)).unwrap();
            assert_eq!(store.pending_updates(ID).unwrap(), i + 1);
        }

        store.compact(ID).unwrap();
        assert_eq!(store.pending_updates(ID).unwrap(), 0);
        assert_eq!(text_of(&store.load(ID).unwrap()), "one two three");

        store.apply_update(ID, &client.insert(0, "zero ")).unwrap();
        assert_eq!(text_of(&store.load(ID).unwrap()), "zero one two three");

        store.compact(ID).unwrap();
        store.compact(ID).unwrap();
        assert_eq!(text_of(&store.load(ID).unwrap()), "zero one two three");
    }

    #[test]
    fn compact_if_needed_respects_threshold() {
        let mut store = DocStore::open_in_memory().unwrap();
        let client = Client::new();
        store.apply_update(ID, &client.insert(0, "a")).unwrap();
        store.apply_update(ID, &client.insert(1, "b")).unwrap();
        assert!(!store.compact_if_needed(ID, 3).unwrap());
        store.apply_update(ID, &client.insert(2, "c")).unwrap();
        assert!(store.compact_if_needed(ID, 3).unwrap());
        assert_eq!(store.pending_updates(ID).unwrap(), 0);
        assert_eq!(text_of(&store.load(ID).unwrap()), "abc");
    }

    #[test]
    fn data_survives_reopening_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        let client = Client::new();
        {
            let mut store = DocStore::open(&path).unwrap();
            store.apply_update(ID, &client.insert(0, "saved")).unwrap();
            store.compact(ID).unwrap();
            store
                .apply_update(ID, &client.insert(5, " and logged"))
                .unwrap();
        }
        let store = DocStore::open(&path).unwrap();
        assert_eq!(text_of(&store.load(ID).unwrap()), "saved and logged");
    }

    #[test]
    fn concurrent_edits_merge() {
        let store = DocStore::open_in_memory().unwrap();
        let alice = Client::new();
        let base = alice.insert(0, "shared");
        store.apply_update(ID, &base).unwrap();

        let bob = Client::new();
        bob.sync_from(&base);

        store.apply_update(ID, &alice.insert(0, "A:")).unwrap();
        store.apply_update(ID, &bob.insert(6, ":B")).unwrap();

        assert_eq!(text_of(&store.load(ID).unwrap()), "A:shared:B");
    }

    #[test]
    fn diff_contains_only_what_the_peer_is_missing() {
        let store = DocStore::open_in_memory().unwrap();
        let author = Client::new();
        let first = author.insert(0, "first");
        store.apply_update(ID, &first).unwrap();
        store
            .apply_update(ID, &author.insert(5, " second"))
            .unwrap();

        let peer = Client::new();
        peer.sync_from(&first);
        let sv = peer.doc.transact().state_vector().encode_v1();
        let diff = store.encode_diff(ID, &sv).unwrap();

        assert!(diff.len() < store.encode_state(ID).unwrap().len());
        peer.sync_from(&diff);
        assert_eq!(text_of(&peer.doc), "first second");
    }

    #[test]
    fn rejects_bad_input() {
        let store = DocStore::open_in_memory().unwrap();
        assert!(matches!(
            store.apply_update(ID, &[0xff, 0x00, 0x13]),
            Err(Error::InvalidUpdate(_))
        ));
        assert_eq!(
            store.pending_updates(ID).unwrap(),
            0,
            "bad bytes must not be stored"
        );
        assert!(matches!(
            store.apply_update("  ", &[0, 0]),
            Err(Error::EmptyDocId)
        ));
        assert!(matches!(
            store.encode_diff(ID, &[0xff, 0xff]),
            Err(Error::InvalidStateVector(_))
        ));
    }

    #[test]
    fn delete_removes_snapshot_and_log() {
        let mut store = DocStore::open_in_memory().unwrap();
        let client = Client::new();
        store.apply_update(ID, &client.insert(0, "gone")).unwrap();
        store.compact(ID).unwrap();
        store.apply_update(ID, &client.insert(4, " soon")).unwrap();

        store.delete(ID).unwrap();
        assert!(!store.exists(ID).unwrap());
        assert_eq!(text_of(&store.load(ID).unwrap()), "");
    }

    #[test]
    fn local_workspace_id_is_stable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        let first = DocStore::open(&path).unwrap().local_workspace_id().unwrap();
        let store = DocStore::open(&path).unwrap();
        assert_eq!(store.local_workspace_id().unwrap(), first);
        assert_eq!(store.local_workspace_id().unwrap(), first);
    }

    #[test]
    fn settings_upsert() {
        let store = DocStore::open_in_memory().unwrap();
        assert_eq!(store.setting("k").unwrap(), None);
        store.set_setting("k", "1").unwrap();
        store.set_setting("k", "2").unwrap();
        assert_eq!(store.setting("k").unwrap().as_deref(), Some("2"));
    }

    #[test]
    fn migrations_are_valid() {
        MIGRATIONS.validate().unwrap();
    }
}
