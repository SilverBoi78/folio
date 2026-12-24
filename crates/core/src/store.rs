use std::fs;
use std::path::{Path, PathBuf};
use web_time::Instant;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, params, params_from_iter};
use rusqlite_migration::{M, Migrations};
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

use crate::database::{self, DbRow, Query};
use crate::index::{self, Backlink, SearchHit, TagCount, TaskEntry};
use crate::time::now_ms;
use crate::{Error, Result};

const MIGRATION_LIST: &[M<'static>] = &[
    M::up(include_str!("../migrations/0001_docs.sql")),
    M::up(include_str!("../migrations/0002_settings.sql")),
    M::up(include_str!("../migrations/0003_index.sql")),
    M::up(include_str!("../migrations/0004_databases.sql")),
    M::up(include_str!("../migrations/0005_tasks.sql")),
    M::up(include_str!("../migrations/0006_sync.sql")),
];
const MIGRATIONS: Migrations<'static> = Migrations::from_slice(MIGRATION_LIST);

pub const DEFAULT_COMPACT_THRESHOLD: usize = 200;

const STATEMENT_CACHE: usize = 64;
const LOCAL_WORKSPACE_KEY: &str = "local_workspace_id";
pub(crate) const INDEX_VERSION_KEY: &str = "index_version";
const INDEX_VERSION: &str = "3";

pub struct DocStore {
    conn: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repair {
    pub damaged_copy: PathBuf,
    pub recovered: usize,
    pub lost: usize,
}

#[derive(Debug, Default)]
pub struct Batch {
    pub visited: usize,
    pub errors: Vec<(String, Error)>,
}

impl DocStore {
    pub fn open_checked(path: impl AsRef<Path>) -> Result<(Self, Option<Repair>)> {
        let path = path.as_ref();
        if !path.exists() || healthy(path)? {
            return Ok((Self::open(path)?, None));
        }
        let repair = salvage(path)?;
        Ok((Self::open(path)?, Some(repair)))
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::open_with(Connection::open(path)?)
    }

    #[cfg(target_family = "wasm")]
    pub fn open_exclusive(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "page_size", 16_384)?;
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -32_000)?;
        conn.pragma_update(None, "wal_autocheckpoint", 2_000)?;
        Self::open_with(conn)
    }

    fn open_with(conn: Connection) -> Result<Self> {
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
        conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);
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
        let found = query_one(
            &self.conn,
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

    pub fn state_vector(&self, doc_id: &str) -> Result<Vec<u8>> {
        let doc = self.load(doc_id)?;
        let txn = doc.transact();
        Ok(txn.state_vector().encode_v1())
    }

    pub fn encode_diff(&self, doc_id: &str, state_vector: &[u8]) -> Result<Vec<u8>> {
        let sv = StateVector::decode_v1(state_vector)
            .map_err(|e| Error::InvalidStateVector(e.to_string()))?;
        let doc = self.load(doc_id)?;
        let txn = doc.transact();
        Ok(txn.encode_state_as_update_v1(&sv))
    }

    pub fn apply_update(&self, doc_id: &str, update: &[u8]) -> Result<()> {
        self.apply_updates(&[(doc_id, update)])
    }

    pub fn apply_updates(&self, updates: &[(&str, &[u8])]) -> Result<()> {
        for (doc_id, update) in updates {
            check_id(doc_id)?;
            Update::decode_v1(update).map_err(|e| Error::InvalidUpdate(e.to_string()))?;
        }
        let tx = self.conn.unchecked_transaction()?;
        for (doc_id, update) in updates {
            execute(
                &tx,
                "INSERT INTO doc_updates (doc_id, data, created_at) VALUES (?1, ?2, ?3)",
                params![doc_id, update, now_ms()],
            )?;
            index::enqueue(&tx, doc_id)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn pending_updates(&self, doc_id: &str) -> Result<usize> {
        check_id(doc_id)?;
        let n: i64 = query_one(
            &self.conn,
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

    pub fn compact_docs(&mut self, ids: &[String], deadline: Option<Instant>) -> Result<Batch> {
        self.each_doc(ids, deadline, compact_in)
    }

    pub fn index_docs(&mut self, ids: &[String], deadline: Option<Instant>) -> Result<Batch> {
        self.each_doc(ids, deadline, |conn, doc_id| {
            let (doc, _) = load_doc(conn, doc_id)?;
            index::index_doc(conn, doc_id, &doc)
        })
    }

    fn each_doc(
        &mut self,
        ids: &[String],
        deadline: Option<Instant>,
        work: impl Fn(&Connection, &str) -> Result<()>,
    ) -> Result<Batch> {
        let mut batch = Batch::default();
        let mut tx = self.conn.transaction()?;
        for doc_id in ids {
            let point = tx.savepoint()?;
            match check_id(doc_id).and_then(|()| work(&point, doc_id)) {
                Ok(()) => point.commit()?,
                Err(e) => {
                    point.finish()?;
                    batch.errors.push((doc_id.clone(), e));
                }
            }
            batch.visited += 1;
            if deadline.is_some_and(|at| Instant::now() >= at) {
                break;
            }
        }
        tx.commit()?;
        Ok(batch)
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
        execute(&tx, "DELETE FROM docs WHERE id = ?1", [doc_id])?;
        execute(&tx, "DELETE FROM doc_updates WHERE doc_id = ?1", [doc_id])?;
        index::remove_doc(&tx, doc_id)?;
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

    pub fn link_targets(&self, page_id: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT target_id FROM links WHERE source_id = ?1")?;
        let targets = stmt
            .query_map([page_id], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(targets)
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
        let edited = query_one(
            &self.conn,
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
        let value = query_one(
            &self.conn,
            "SELECT value FROM settings WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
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

    pub fn doc_ids(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM docs UNION SELECT doc_id FROM doc_updates ORDER BY 1")?;
        let ids = stmt
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(ids)
    }

    pub fn attachment_synced(&self, id: &str) -> Result<bool> {
        let found = query_one(
            &self.conn,
            "SELECT EXISTS(SELECT 1 FROM synced_attachments WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        Ok(found)
    }

    pub fn mark_attachment_synced(&self, id: &str) -> Result<()> {
        execute(
            &self.conn,
            "INSERT OR IGNORE INTO synced_attachments (id) VALUES (?1)",
            [id],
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

fn healthy(path: &Path) -> Result<bool> {
    let conn = Connection::open(path)?;
    let checked = conn.prepare("PRAGMA quick_check").and_then(|mut stmt| {
        stmt.query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()
    });
    match checked {
        Ok(lines) => Ok(lines == ["ok"]),
        Err(e) if crate::error::is_damage(&e) => Ok(false),
        Err(e) => Err(e.into()),
    }
}

struct Salvaged {
    recovered: usize,
    lost: usize,
}

const SALVAGE_TABLES: &[(&str, &str, Option<usize>)] = &[
    ("settings", "key, value", None),
    ("docs", "id, snapshot, updated_at", Some(1)),
    ("doc_updates", "seq, doc_id, data, created_at", Some(2)),
    ("synced_attachments", "id", None),
];

fn salvage(path: &Path) -> Result<Repair> {
    let fresh_path = with_suffix(path, ".repairing");
    remove_db_files(&fresh_path)?;
    let mut total = Salvaged {
        recovered: 0,
        lost: 0,
    };
    {
        let old = Connection::open(path)?;
        let mut fresh = DocStore::open(&fresh_path)?;
        let tx = fresh.conn.transaction()?;
        for (table, columns, update_col) in SALVAGE_TABLES {
            let part = copy_table(&old, &tx, table, columns, *update_col);
            if *table == "docs" || *table == "doc_updates" {
                total.recovered += part.recovered;
                total.lost += part.lost;
            }
        }
        index::reset(&tx)?;
        tx.commit()?;
        fresh
            .conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    }
    let damaged_copy = with_suffix(path, &format!(".damaged-{}", now_ms()));
    for ext in ["", "-wal", "-shm"] {
        let from = with_suffix(path, ext);
        if from.exists() {
            fs::rename(&from, with_suffix(&damaged_copy, ext))?;
        }
    }
    for ext in ["", "-wal", "-shm"] {
        let from = with_suffix(&fresh_path, ext);
        if from.exists() {
            fs::rename(&from, with_suffix(path, ext))?;
        }
    }
    if let Some(dir) = path.parent() {
        crate::fsutil::sync_dir(dir)?;
    }
    Ok(Repair {
        damaged_copy,
        recovered: total.recovered,
        lost: total.lost,
    })
}

fn copy_table(
    old: &Connection,
    fresh: &Transaction<'_>,
    table: &str,
    columns: &str,
    update_col: Option<usize>,
) -> Salvaged {
    let width = columns.split(',').count();
    let insert = format!(
        "INSERT OR REPLACE INTO {table} ({columns}) VALUES ({})",
        vec!["?"; width].join(", ")
    );
    let select = format!("SELECT {columns} FROM {table} WHERE rowid = ?1");
    let (rowids, mut lost) = readable_rowids(old, table);
    let mut recovered = 0;
    for rowid in rowids {
        let row = old.query_row(&select, [rowid], |row| {
            (0..width)
                .map(|i| row.get::<_, Value>(i))
                .collect::<rusqlite::Result<Vec<_>>>()
        });
        let Ok(values) = row else {
            lost += 1;
            continue;
        };
        if let Some(col) = update_col {
            let readable = matches!(&values[col], Value::Blob(b) if Update::decode_v1(b).is_ok());
            if !readable {
                lost += 1;
                continue;
            }
        }
        match fresh.execute(&insert, params_from_iter(values)) {
            Ok(_) => recovered += 1,
            Err(_) => lost += 1,
        }
    }
    Salvaged { recovered, lost }
}

fn readable_rowids(conn: &Connection, table: &str) -> (Vec<i64>, usize) {
    const PROBE: i64 = 4096;
    const MAX_GAPS: usize = 64;
    let next = format!("SELECT rowid FROM {table} WHERE rowid > ?1 ORDER BY rowid LIMIT 1");
    let point = format!("SELECT rowid FROM {table} WHERE rowid = ?1");
    if conn.prepare(&next).is_err() {
        return (Vec::new(), 1);
    }
    let mut ids = Vec::new();
    let mut after = 0;
    let mut gaps = 0;
    loop {
        match conn
            .query_row(&next, [after], |row| row.get::<_, i64>(0))
            .optional()
        {
            Ok(Some(id)) => {
                ids.push(id);
                after = id;
            }
            Ok(None) => break,
            Err(_) => {
                gaps += 1;
                if gaps > MAX_GAPS {
                    break;
                }
                let end = after.saturating_add(PROBE);
                for id in after + 1..=end {
                    if let Ok(Some(found)) = conn
                        .query_row(&point, [id], |row| row.get::<_, i64>(0))
                        .optional()
                    {
                        ids.push(found);
                    }
                }
                after = end;
            }
        }
    }
    (ids, gaps)
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

fn remove_db_files(path: &Path) -> Result<()> {
    for ext in ["", "-wal", "-shm"] {
        match fs::remove_file(with_suffix(path, ext)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn execute(
    conn: &Connection,
    sql: &str,
    params: impl Params,
) -> rusqlite::Result<usize> {
    conn.prepare_cached(sql)?.execute(params)
}

pub(crate) fn query_one<T>(
    conn: &Connection,
    sql: &str,
    params: impl Params,
    read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
) -> rusqlite::Result<T> {
    conn.prepare_cached(sql)?.query_row(params, read)
}

fn check_id(doc_id: &str) -> Result<()> {
    if doc_id.trim().is_empty() {
        return Err(Error::EmptyDocId);
    }
    Ok(())
}

fn load_doc(conn: &Connection, doc_id: &str) -> Result<(Doc, Option<i64>)> {
    let snapshot: Option<Vec<u8>> = query_one(
        conn,
        "SELECT snapshot FROM docs WHERE id = ?1",
        [doc_id],
        |row| row.get(0),
    )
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

fn compact_in(tx: &Connection, doc_id: &str) -> Result<()> {
    let (doc, last_seq) = load_doc(tx, doc_id)?;
    let Some(last_seq) = last_seq else {
        return Ok(());
    };
    let snapshot = doc
        .transact()
        .encode_state_as_update_v1(&StateVector::default());
    let edited: i64 = query_one(
        tx,
        "SELECT MAX(created_at) FROM doc_updates WHERE doc_id = ?1 AND seq <= ?2",
        params![doc_id, last_seq],
        |row| row.get(0),
    )?;
    execute(
        tx,
        "INSERT INTO docs (id, snapshot, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT (id) DO UPDATE SET snapshot = excluded.snapshot,
             updated_at = MAX(docs.updated_at, excluded.updated_at)",
        params![doc_id, snapshot, edited],
    )?;
    execute(
        tx,
        "DELETE FROM doc_updates WHERE doc_id = ?1 AND seq <= ?2",
        params![doc_id, last_seq],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(
            store.state_vector(ID).unwrap(),
            author.doc.transact().state_vector().encode_v1()
        );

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
    fn lists_docs_and_remembers_synced_attachments() {
        let mut store = DocStore::open_in_memory().unwrap();
        let client = Client::new();
        store.apply_update("b", &client.insert(0, "x")).unwrap();
        store.apply_update("a", &client.insert(0, "y")).unwrap();
        store.compact("a").unwrap();
        assert_eq!(store.doc_ids().unwrap(), ["a", "b"]);

        let id = "c".repeat(64);
        assert!(!store.attachment_synced(&id).unwrap());
        store.mark_attachment_synced(&id).unwrap();
        store.mark_attachment_synced(&id).unwrap();
        assert!(store.attachment_synced(&id).unwrap());
    }

    #[test]
    fn settings_upsert() {
        let store = DocStore::open_in_memory().unwrap();
        assert_eq!(store.setting("k").unwrap(), None);
        store.set_setting("k", "1").unwrap();
        store.set_setting("k", "2").unwrap();
        assert_eq!(store.setting("k").unwrap().as_deref(), Some("2"));
    }

    fn damage(path: &Path, table: &str, leaves: impl Fn(&[i64]) -> Vec<i64>) {
        let (pages, size): (Vec<i64>, usize) = {
            let conn = Connection::open(path).unwrap();
            conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
                .unwrap();
            let size: i64 = conn
                .query_row("PRAGMA page_size", [], |r| r.get(0))
                .unwrap();
            let mut stmt = conn
                .prepare("SELECT pageno FROM dbstat WHERE name = ?1 AND pagetype = 'leaf' ORDER BY pageno")
                .unwrap();
            let pages = stmt
                .query_map([table], |r| r.get(0))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            (pages, size as usize)
        };
        let mut bytes = fs::read(path).unwrap();
        for page in leaves(&pages) {
            let at = (page as usize - 1) * size;
            bytes[at..at + size].fill(0xa5);
        }
        fs::write(path, bytes).unwrap();
    }

    fn doc_id(i: usize) -> String {
        format!("0199a0c4-0000-7000-8000-{i:012}")
    }

    #[test]
    fn healthy_and_new_files_open_without_repair() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        let (store, repair) = DocStore::open_checked(&path).unwrap();
        assert_eq!(repair, None);
        store
            .apply_update(ID, &Client::new().insert(0, "kept"))
            .unwrap();
        drop(store);
        let (store, repair) = DocStore::open_checked(&path).unwrap();
        assert_eq!(repair, None);
        assert_eq!(text_of(&store.load(ID).unwrap()), "kept");
    }

    #[test]
    fn a_damaged_search_index_is_rebuilt_without_losing_anything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        {
            let mut store = DocStore::open(&path).unwrap();
            for i in 0..300 {
                let client = Client::new();
                let id = doc_id(i);
                store
                    .apply_update(&id, &client.insert(0, &format!("note number {i} ")))
                    .unwrap();
                if i % 2 == 0 {
                    store.compact(&id).unwrap();
                }
                store
                    .apply_update(&id, &client.insert(0, "lorem ipsum dolor sit amet "))
                    .unwrap();
            }
            store.set_setting("local_workspace_id", "ws-1").unwrap();
            store
                .conn
                .execute_batch(
                    "INSERT INTO fts (title, body) SELECT 'filler', printf('%.*c', 900, 'x') FROM doc_updates;",
                )
                .unwrap();
        }
        damage(&path, "fts_data", |pages| pages.to_vec());

        let (store, repair) = DocStore::open_checked(&path).unwrap();
        let repair = repair.expect("damage is noticed");
        assert_eq!(repair.lost, 0);
        assert_eq!(repair.recovered, 600);
        assert!(repair.damaged_copy.exists());
        assert_eq!(
            store.setting("local_workspace_id").unwrap().as_deref(),
            Some("ws-1")
        );
        for i in 0..300 {
            assert_eq!(
                text_of(&store.load(&doc_id(i)).unwrap()),
                format!("lorem ipsum dolor sit amet note number {i} ")
            );
        }
        assert_eq!(store.index_queue().unwrap().len(), 300);
        drop(store);
        assert_eq!(DocStore::open_checked(&path).unwrap().1, None);
    }

    #[test]
    fn damaged_changes_lose_only_what_was_on_the_bad_page() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        {
            let store = DocStore::open(&path).unwrap();
            for i in 0..400 {
                let text = format!("{i:04} {}", "words ".repeat(40));
                store
                    .apply_update(&doc_id(i), &Client::new().insert(0, &text))
                    .unwrap();
            }
        }
        damage(&path, "doc_updates", |pages| vec![pages[pages.len() / 2]]);

        let (store, repair) = DocStore::open_checked(&path).unwrap();
        let repair = repair.expect("damage is noticed");
        assert!(repair.lost > 0);
        assert!(repair.recovered >= 380, "kept {}", repair.recovered);
        assert!(repair.recovered < 400);
        let survivors = (0..400)
            .filter(|&i| text_of(&store.load(&doc_id(i)).unwrap()).starts_with(&format!("{i:04} ")))
            .count();
        assert_eq!(survivors, repair.recovered);
        store
            .apply_update(ID, &Client::new().insert(0, "still works"))
            .unwrap();
    }

    #[test]
    fn a_file_that_is_not_a_database_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        fs::write(
            &path,
            b"this is not a database, just some text that got here",
        )
        .unwrap();
        let (store, repair) = DocStore::open_checked(&path).unwrap();
        let repair = repair.unwrap();
        assert_eq!(repair.recovered, 0);
        assert!(repair.lost > 0);
        assert_eq!(
            fs::read(&repair.damaged_copy).unwrap(),
            b"this is not a database, just some text that got here"
        );
        store
            .apply_update(ID, &Client::new().insert(0, "fresh"))
            .unwrap();
        assert_eq!(text_of(&store.load(ID).unwrap()), "fresh");
    }

    #[test]
    fn migrations_are_valid() {
        MIGRATIONS.validate().unwrap();
    }
}
