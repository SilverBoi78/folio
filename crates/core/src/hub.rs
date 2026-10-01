//! The local document hub (PLAN.md, "How Rust and the UI share a doc").
//!
//! Every open editor is a Yjs peer that subscribes to a document. Updates from
//! one peer are persisted and then forwarded to every other peer of that
//! document. The sync engine (Phase 8) plugs in as one more subscriber.
//!
//! Persisting appends to the update log right away, so nothing typed is lost.
//! Folding the log into a snapshot is debounced: a document is compacted once
//! it has been quiet for a moment (see [`DocHub::compact_idle`]), or straight
//! away if its log grows past [`DEFAULT_COMPACT_THRESHOLD`].

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::store::DEFAULT_COMPACT_THRESHOLD;
use crate::{DocStore, Result};

/// Receives updates for one subscribed document. Returns `false` once the
/// receiving end is gone, which drops the subscription.
pub type Listener = Box<dyn Fn(&[u8]) -> bool + Send>;

/// How long a document must go without writes before it is compacted.
pub const DEFAULT_IDLE_COMPACTION: Duration = Duration::from_secs(3);

pub struct DocHub {
    store: DocStore,
    subscribers: HashMap<String, Vec<(String, Listener)>>,
    /// Documents with log entries written since their last compaction, and when.
    dirty: HashMap<String, Instant>,
}

impl DocHub {
    pub fn new(store: DocStore) -> Self {
        Self {
            store,
            subscribers: HashMap::new(),
            dirty: HashMap::new(),
        }
    }

    pub fn store(&self) -> &DocStore {
        &self.store
    }

    /// Subscribes `subscriber` to `doc_id` and returns the document's full
    /// state as a Yjs v1 update. Opening again with the same subscriber id
    /// replaces its listener.
    pub fn open(&mut self, doc_id: &str, subscriber: &str, listener: Listener) -> Result<Vec<u8>> {
        let state = self.store.encode_state(doc_id)?;
        let subs = self.subscribers.entry(doc_id.to_owned()).or_default();
        subs.retain(|(id, _)| id != subscriber);
        subs.push((subscriber.to_owned(), listener));
        Ok(state)
    }

    pub fn close(&mut self, doc_id: &str, subscriber: &str) {
        if let Some(subs) = self.subscribers.get_mut(doc_id) {
            subs.retain(|(id, _)| id != subscriber);
            if subs.is_empty() {
                self.subscribers.remove(doc_id);
            }
        }
    }

    /// Number of live subscribers of `doc_id`.
    pub fn subscriber_count(&self, doc_id: &str) -> usize {
        self.subscribers.get(doc_id).map_or(0, Vec::len)
    }

    /// Persists an update and forwards it to every subscriber except `origin`
    /// (the peer that produced it, which already has it).
    pub fn apply_update(
        &mut self,
        doc_id: &str,
        update: &[u8],
        origin: Option<&str>,
    ) -> Result<()> {
        self.apply_update_at(doc_id, update, origin, Instant::now())
    }

    fn apply_update_at(
        &mut self,
        doc_id: &str,
        update: &[u8],
        origin: Option<&str>,
        now: Instant,
    ) -> Result<()> {
        self.store.apply_update(doc_id, update)?;
        if self
            .store
            .compact_if_needed(doc_id, DEFAULT_COMPACT_THRESHOLD)?
        {
            self.dirty.remove(doc_id);
        } else {
            self.dirty.insert(doc_id.to_owned(), now);
        }

        if let Some(subs) = self.subscribers.get_mut(doc_id) {
            subs.retain(|(id, listener)| Some(id.as_str()) == origin || listener(update));
            if subs.is_empty() {
                self.subscribers.remove(doc_id);
            }
        }
        Ok(())
    }

    /// Deletes a document for good. Its subscribers are dropped.
    pub fn delete(&mut self, doc_id: &str) -> Result<()> {
        self.store.delete(doc_id)?;
        self.subscribers.remove(doc_id);
        self.dirty.remove(doc_id);
        Ok(())
    }

    /// Compacts every document that has had no writes for at least `idle`.
    /// Returns how many were compacted. Call it periodically.
    pub fn compact_idle(&mut self, now: Instant, idle: Duration) -> Result<usize> {
        let due: Vec<String> = self
            .dirty
            .iter()
            .filter(|(_, last)| now.saturating_duration_since(**last) >= idle)
            .map(|(id, _)| id.clone())
            .collect();
        for doc_id in &due {
            self.store.compact(doc_id)?;
            self.dirty.remove(doc_id);
        }
        Ok(due.len())
    }

    /// Compacts every document with pending writes, e.g. when the app quits.
    pub fn compact_all(&mut self) -> Result<usize> {
        let ids: Vec<String> = self.dirty.drain().map(|(id, _)| id).collect();
        for doc_id in &ids {
            self.store.compact(doc_id)?;
        }
        Ok(ids.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use yrs::updates::decoder::Decode;
    use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

    const ID: &str = "0199a0c4-0000-7000-8000-0000000000b1";

    fn update_with_text(s: &str) -> Vec<u8> {
        let doc = Doc::new();
        doc.get_or_insert_text("content")
            .insert(&mut doc.transact_mut(), 0, s);
        doc.transact()
            .encode_state_as_update_v1(&StateVector::default())
    }

    fn text_of_state(state: &[u8]) -> String {
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(Update::decode_v1(state).unwrap())
            .unwrap();
        doc.get_or_insert_text("content")
            .get_string(&doc.transact())
    }

    /// A listener that records what it receives.
    fn recorder() -> (Listener, Arc<Mutex<Vec<Vec<u8>>>>) {
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = got.clone();
        let listener: Listener = Box::new(move |u| {
            sink.lock().unwrap().push(u.to_vec());
            true
        });
        (listener, got)
    }

    fn hub() -> DocHub {
        DocHub::new(DocStore::open_in_memory().unwrap())
    }

    #[test]
    fn open_returns_the_persisted_state() {
        let mut hub = hub();
        hub.apply_update(ID, &update_with_text("hi"), None).unwrap();
        let (listener, _) = recorder();
        let state = hub.open(ID, "a", listener).unwrap();
        assert_eq!(text_of_state(&state), "hi");
    }

    #[test]
    fn updates_reach_other_subscribers_but_not_the_sender() {
        let mut hub = hub();
        let (la, got_a) = recorder();
        let (lb, got_b) = recorder();
        hub.open(ID, "a", la).unwrap();
        hub.open(ID, "b", lb).unwrap();

        let update = update_with_text("from a");
        hub.apply_update(ID, &update, Some("a")).unwrap();

        assert!(
            got_a.lock().unwrap().is_empty(),
            "the sender already has its own update"
        );
        assert_eq!(*got_b.lock().unwrap(), vec![update]);
    }

    #[test]
    fn closed_and_dead_subscribers_are_dropped() {
        let mut hub = hub();
        let (la, got_a) = recorder();
        hub.open(ID, "a", la).unwrap();
        hub.open(ID, "dead", Box::new(|_| false)).unwrap();
        assert_eq!(hub.subscriber_count(ID), 2);

        hub.apply_update(ID, &update_with_text("x"), None).unwrap();
        assert_eq!(
            hub.subscriber_count(ID),
            1,
            "a listener that returns false is removed"
        );
        assert_eq!(got_a.lock().unwrap().len(), 1);

        hub.close(ID, "a");
        assert_eq!(hub.subscriber_count(ID), 0);
        hub.apply_update(ID, &update_with_text("y"), None).unwrap();
        assert_eq!(got_a.lock().unwrap().len(), 1);
    }

    #[test]
    fn reopening_replaces_the_listener() {
        let mut hub = hub();
        let (old, got_old) = recorder();
        let (new, got_new) = recorder();
        hub.open(ID, "a", old).unwrap();
        hub.open(ID, "a", new).unwrap();
        assert_eq!(hub.subscriber_count(ID), 1);

        hub.apply_update(ID, &update_with_text("x"), None).unwrap();
        assert!(got_old.lock().unwrap().is_empty());
        assert_eq!(got_new.lock().unwrap().len(), 1);
    }

    #[test]
    fn compaction_waits_until_the_doc_is_idle() {
        let mut hub = hub();
        let t0 = Instant::now();
        let idle = Duration::from_secs(3);
        hub.apply_update_at(ID, &update_with_text("a"), None, t0)
            .unwrap();
        hub.apply_update_at(
            ID,
            &update_with_text("b"),
            None,
            t0 + Duration::from_secs(2),
        )
        .unwrap();

        // Still being edited: the last write was only 2s ago.
        assert_eq!(
            hub.compact_idle(t0 + Duration::from_secs(4), idle).unwrap(),
            0
        );
        assert_eq!(hub.store().pending_updates(ID).unwrap(), 2);

        assert_eq!(
            hub.compact_idle(t0 + Duration::from_secs(5), idle).unwrap(),
            1
        );
        assert_eq!(hub.store().pending_updates(ID).unwrap(), 0);
        // Nothing new was written, so there is nothing to do next time.
        assert_eq!(
            hub.compact_idle(t0 + Duration::from_secs(60), idle)
                .unwrap(),
            0
        );

        let state = hub.store().encode_state(ID).unwrap();
        let text = text_of_state(&state);
        assert!(
            text == "ab" || text == "ba",
            "both writes survive compaction: {text}"
        );
    }

    #[test]
    fn compact_all_flushes_every_dirty_doc() {
        let mut hub = hub();
        let other = "0199a0c4-0000-7000-8000-0000000000b2";
        hub.apply_update(ID, &update_with_text("a"), None).unwrap();
        hub.apply_update(other, &update_with_text("b"), None)
            .unwrap();
        assert_eq!(hub.compact_all().unwrap(), 2);
        assert_eq!(hub.store().pending_updates(ID).unwrap(), 0);
        assert_eq!(hub.store().pending_updates(other).unwrap(), 0);
        assert_eq!(hub.compact_all().unwrap(), 0);
    }

    #[test]
    fn delete_forgets_the_doc() {
        let mut hub = hub();
        let (la, _) = recorder();
        hub.open(ID, "a", la).unwrap();
        hub.apply_update(ID, &update_with_text("bye"), None)
            .unwrap();
        hub.delete(ID).unwrap();
        assert!(!hub.store().exists(ID).unwrap());
        assert_eq!(hub.subscriber_count(ID), 0);
        assert_eq!(hub.compact_all().unwrap(), 0);
    }

    #[test]
    fn everything_survives_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        let editor = Doc::new();
        let text = editor.get_or_insert_text("content");
        let type_text = |at: u32, s: &str| {
            let before = editor.transact().state_vector();
            text.insert(&mut editor.transact_mut(), at, s);
            editor.transact().encode_state_as_update_v1(&before)
        };

        {
            let mut hub = DocHub::new(DocStore::open(&path).unwrap());
            hub.apply_update(ID, &type_text(0, "folded"), Some("editor"))
                .unwrap();
            hub.compact_all().unwrap();
            // Typed after the last compaction, then the app quits without one.
            hub.apply_update(ID, &type_text(6, " and logged"), Some("editor"))
                .unwrap();
        }

        let mut hub = DocHub::new(DocStore::open(&path).unwrap());
        let (listener, _) = recorder();
        let state = hub.open(ID, "editor", listener).unwrap();
        assert_eq!(text_of_state(&state), "folded and logged");
    }

    #[test]
    fn rejected_updates_are_not_forwarded() {
        let mut hub = hub();
        let (la, got_a) = recorder();
        hub.open(ID, "a", la).unwrap();
        assert!(hub.apply_update(ID, &[0xff, 0xff], Some("b")).is_err());
        assert!(got_a.lock().unwrap().is_empty());
    }
}
