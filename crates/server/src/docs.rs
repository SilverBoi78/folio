use folio_core::time;
use folio_protocol::DocKey;
use rusqlite::{Connection, OptionalExtension, params};
use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

use crate::Result;

pub const COMPACT_THRESHOLD: usize = 200;

pub fn append(conn: &Connection, key: &DocKey, update: &[u8]) -> Result<usize> {
    conn.execute(
        "INSERT INTO doc_updates (workspace_id, doc_id, data, created_at) VALUES (?1, ?2, ?3, ?4)",
        params![key.workspace, key.doc, update, time::now_ms()],
    )?;
    pending(conn, key)
}

pub fn pending(conn: &Connection, key: &DocKey) -> Result<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM doc_updates WHERE workspace_id = ?1 AND doc_id = ?2",
        [&key.workspace, &key.doc],
        |row| row.get(0),
    )?;
    Ok(n as usize)
}

pub fn load(conn: &Connection, key: &DocKey) -> Result<(Doc, Option<i64>)> {
    let snapshot: Option<Vec<u8>> = conn
        .query_row(
            "SELECT snapshot FROM docs WHERE workspace_id = ?1 AND doc_id = ?2",
            [&key.workspace, &key.doc],
            |row| row.get(0),
        )
        .optional()?;
    let mut stmt = conn.prepare_cached(
        "SELECT seq, data FROM doc_updates WHERE workspace_id = ?1 AND doc_id = ?2 ORDER BY seq",
    )?;
    let rows = stmt.query_map([&key.workspace, &key.doc], |row| {
        Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?))
    })?;

    let doc = Doc::new();
    let mut last_seq = None;
    {
        let mut txn = doc.transact_mut();
        if let Some(bytes) = snapshot {
            apply(&mut txn, key, &bytes);
        }
        for row in rows {
            let (seq, bytes) = row?;
            apply(&mut txn, key, &bytes);
            last_seq = Some(seq);
        }
    }
    Ok((doc, last_seq))
}

fn apply(txn: &mut yrs::TransactionMut<'_>, key: &DocKey, bytes: &[u8]) {
    let applied = Update::decode_v1(bytes)
        .map_err(|e| e.to_string())
        .and_then(|u| txn.apply_update(u).map_err(|e| e.to_string()));
    if let Err(e) = applied {
        tracing::warn!(
            "skipped a stored update to {} that no longer applies: {e}",
            key.name()
        );
    }
}

pub fn sync_step(
    conn: &Connection,
    key: &DocKey,
    remote: &StateVector,
) -> Result<(Vec<u8>, StateVector)> {
    let (doc, _) = load(conn, key)?;
    let txn = doc.transact();
    Ok((txn.encode_state_as_update_v1(remote), txn.state_vector()))
}

pub fn compact(conn: &mut Connection, key: &DocKey) -> Result<()> {
    let tx = conn.transaction()?;
    let (doc, last_seq) = load(&tx, key)?;
    let Some(last_seq) = last_seq else {
        return Ok(());
    };
    let snapshot = doc
        .transact()
        .encode_state_as_update_v1(&StateVector::default());
    tx.execute(
        "INSERT INTO docs (workspace_id, doc_id, snapshot, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (workspace_id, doc_id) DO UPDATE SET snapshot = excluded.snapshot,
             updated_at = excluded.updated_at",
        params![key.workspace, key.doc, snapshot, time::now_ms()],
    )?;
    tx.execute(
        "DELETE FROM doc_updates WHERE workspace_id = ?1 AND doc_id = ?2 AND seq <= ?3",
        params![key.workspace, key.doc, last_seq],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn is_empty_update(update: &[u8]) -> Option<bool> {
    Update::decode_v1(update).ok().map(|u| u.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use yrs::{GetString, Text};

    fn setup() -> (Db, DocKey) {
        let db = Db::open_in_memory().unwrap();
        db.with(|c| {
            c.execute(
                "INSERT INTO workspaces VALUES ('ws', 'Home', 0), ('other', 'Other', 0)",
                [],
            )
        })
        .unwrap();
        (db, DocKey::new("ws", "page").unwrap())
    }

    fn edit(doc: &Doc, at: u32, s: &str) -> Vec<u8> {
        let text = doc.get_or_insert_text("t");
        let before = doc.transact().state_vector();
        text.insert(&mut doc.transact_mut(), at, s);
        doc.transact().encode_state_as_update_v1(&before)
    }

    fn text(doc: &Doc) -> String {
        doc.get_or_insert_text("t").get_string(&doc.transact())
    }

    #[test]
    fn log_and_snapshot_round_trip() {
        let (db, key) = setup();
        let client = Doc::new();
        db.with(|c| {
            assert_eq!(append(c, &key, &edit(&client, 0, "Hello"))?, 1);
            assert_eq!(append(c, &key, &edit(&client, 5, " there"))?, 2);
            compact(c, &key)?;
            assert_eq!(pending(c, &key)?, 0);
            append(c, &key, &edit(&client, 11, "!"))?;
            assert_eq!(text(&load(c, &key)?.0), "Hello there!");
            compact(c, &key)?;
            compact(c, &key)?;
            assert_eq!(text(&load(c, &key)?.0), "Hello there!");
            Ok::<_, crate::Error>(())
        })
        .unwrap();
    }

    #[test]
    fn docs_are_scoped_to_their_workspace() {
        let (db, key) = setup();
        let client = Doc::new();
        let other = DocKey::new("other", "page").unwrap();
        db.with(|c| {
            append(c, &key, &edit(&client, 0, "private"))?;
            assert_eq!(text(&load(c, &other)?.0), "");
            Ok::<_, crate::Error>(())
        })
        .unwrap();
    }

    #[test]
    fn sync_step_sends_only_what_is_missing() {
        let (db, key) = setup();
        let author = Doc::new();
        let first = edit(&author, 0, "first");
        let peer = Doc::new();
        peer.transact_mut()
            .apply_update(Update::decode_v1(&first).unwrap())
            .unwrap();
        db.with(|c| {
            append(c, &key, &first)?;
            append(c, &key, &edit(&author, 5, " second"))?;
            let (diff, server_sv) = sync_step(c, &key, &peer.transact().state_vector())?;
            let fresh = Doc::new();
            fresh
                .transact_mut()
                .apply_update(Update::decode_v1(&diff).unwrap())
                .unwrap();
            assert_eq!(text(&fresh), "", "the diff leaves out what the peer has");
            peer.transact_mut()
                .apply_update(Update::decode_v1(&diff).unwrap())
                .unwrap();
            assert_eq!(text(&peer), "first second");
            assert_eq!(server_sv, peer.transact().state_vector());
            Ok::<_, crate::Error>(())
        })
        .unwrap();
    }

    #[test]
    fn a_bad_stored_update_does_not_hide_the_rest() {
        let (db, key) = setup();
        let client = Doc::new();
        db.with(|c| {
            append(c, &key, &edit(&client, 0, "kept"))?;
            append(c, &key, &[0xff, 0xff, 0xff])?;
            assert_eq!(text(&load(c, &key)?.0), "kept");
            compact(c, &key)?;
            assert_eq!(text(&load(c, &key)?.0), "kept");
            Ok::<_, crate::Error>(())
        })
        .unwrap();
    }

    #[test]
    fn empty_updates_are_recognized() {
        assert_eq!(is_empty_update(Update::EMPTY_V1), Some(true));
        assert_eq!(is_empty_update(&edit(&Doc::new(), 0, "x")), Some(false));
        assert_eq!(is_empty_update(&[0xff]), None);
    }
}
