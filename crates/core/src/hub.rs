use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use web_time::Instant;

use crate::store::{Batch, DEFAULT_COMPACT_THRESHOLD};
use crate::{DocStore, Error, Result};

pub type Listener = Box<dyn Fn(&[u8]) -> bool + Send>;

pub type Observer = Box<dyn Fn(&str, &[u8], Option<&str>) + Send>;

pub const DEFAULT_IDLE_COMPACTION: Duration = Duration::from_secs(3);

pub const DEFAULT_INDEX_DELAY: Duration = Duration::from_millis(400);

pub const WORK_BUDGET: Duration = Duration::from_millis(100);

#[derive(Debug, Default)]
pub struct Run {
    pub done: usize,
    pub remaining: usize,
    pub errors: Vec<(String, Error)>,
}

impl Run {
    fn failed(doc_id: &str, error: Error) -> Self {
        Self {
            errors: vec![(doc_id.to_owned(), error)],
            ..Self::default()
        }
    }
}

pub struct DocHub {
    store: DocStore,
    subscribers: HashMap<String, Vec<(String, Listener)>>,
    dirty: HashMap<String, Instant>,
    unindexed: HashMap<String, Instant>,
    changed: HashSet<String>,
    queue_loaded: bool,
    observer: Option<Observer>,
}

pub fn lock(hub: &Mutex<DocHub>) -> MutexGuard<'_, DocHub> {
    hub.lock().unwrap_or_else(PoisonError::into_inner)
}

impl DocHub {
    pub fn new(store: DocStore) -> Self {
        Self {
            store,
            subscribers: HashMap::new(),
            dirty: HashMap::new(),
            unindexed: HashMap::new(),
            changed: HashSet::new(),
            queue_loaded: false,
            observer: None,
        }
    }

    pub fn store(&self) -> &DocStore {
        &self.store
    }

    pub fn set_observer(&mut self, observer: Option<Observer>) {
        self.observer = observer;
    }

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

    pub fn subscriber_count(&self, doc_id: &str) -> usize {
        self.subscribers.get(doc_id).map_or(0, Vec::len)
    }

    pub fn apply_update(
        &mut self,
        doc_id: &str,
        update: &[u8],
        origin: Option<&str>,
    ) -> Result<()> {
        self.apply_update_at(doc_id, update, origin, Instant::now())
    }

    pub fn apply_updates(&mut self, updates: &[(&str, &[u8])], origin: Option<&str>) -> Result<()> {
        self.store.apply_updates(updates)?;
        let now = Instant::now();
        for (doc_id, update) in updates {
            self.note_update(doc_id, update, origin, now);
        }
        Ok(())
    }

    fn apply_update_at(
        &mut self,
        doc_id: &str,
        update: &[u8],
        origin: Option<&str>,
        now: Instant,
    ) -> Result<()> {
        self.store.apply_update(doc_id, update)?;
        self.note_update(doc_id, update, origin, now);
        Ok(())
    }

    fn note_update(&mut self, doc_id: &str, update: &[u8], origin: Option<&str>, now: Instant) {
        match self
            .store
            .compact_if_needed(doc_id, DEFAULT_COMPACT_THRESHOLD)
        {
            Ok(true) => self.dirty.remove(doc_id),
            Ok(false) | Err(_) => self.dirty.insert(doc_id.to_owned(), now),
        };
        self.unindexed.insert(doc_id.to_owned(), now);
        self.changed.insert(doc_id.to_owned());

        if let Some(subs) = self.subscribers.get_mut(doc_id) {
            subs.retain(|(id, listener)| Some(id.as_str()) == origin || listener(update));
            if subs.is_empty() {
                self.subscribers.remove(doc_id);
            }
        }
        if let Some(observer) = &self.observer {
            observer(doc_id, update, origin);
        }
    }

    pub fn delete(&mut self, doc_id: &str) -> Result<()> {
        self.store.delete(doc_id)?;
        self.subscribers.remove(doc_id);
        self.dirty.remove(doc_id);
        self.unindexed.remove(doc_id);
        self.changed.insert(doc_id.to_owned());
        Ok(())
    }

    pub fn take_changed(&mut self) -> HashSet<String> {
        std::mem::take(&mut self.changed)
    }

    pub fn index_idle(&mut self, now: Instant, delay: Duration, budget: Duration) -> Run {
        if let Err(e) = self.load_index_queue(now.checked_sub(delay).unwrap_or(now)) {
            return Run::failed("", e);
        }
        let due = due_ids(&self.unindexed, now, delay);
        self.index_ids(due, Some(budget))
    }

    pub fn index_recent(&mut self, budget: Duration) -> Run {
        self.index_all(Some(budget))
    }

    pub fn index_pending(&mut self) -> Run {
        self.index_all(None)
    }

    pub fn reset_index(&mut self) -> Result<()> {
        self.store.reset_index()?;
        self.queue_loaded = false;
        Ok(())
    }

    fn load_index_queue(&mut self, at: Instant) -> Result<()> {
        if self.queue_loaded {
            return Ok(());
        }
        for id in self.store.index_queue()? {
            self.unindexed.entry(id).or_insert(at);
        }
        self.queue_loaded = true;
        Ok(())
    }

    fn index_all(&mut self, budget: Option<Duration>) -> Run {
        let now = Instant::now();
        if let Err(e) = self.load_index_queue(now.checked_sub(DEFAULT_INDEX_DELAY).unwrap_or(now)) {
            return Run::failed("", e);
        }
        let all = due_ids(&self.unindexed, now, Duration::ZERO);
        self.index_ids(all, budget)
    }

    fn index_ids(&mut self, ids: Vec<String>, budget: Option<Duration>) -> Run {
        if ids.is_empty() {
            return Run::default();
        }
        let batch = self.store.index_docs(&ids, deadline(budget));
        settle(&mut self.unindexed, &ids, batch)
    }

    pub fn compact_idle(&mut self, now: Instant, idle: Duration, budget: Duration) -> Run {
        let due = due_ids(&self.dirty, now, idle);
        self.compact_ids(due, Some(budget))
    }

    pub fn compact_all(&mut self) -> Run {
        let all = self.dirty.keys().cloned().collect();
        self.compact_ids(all, None)
    }

    fn compact_ids(&mut self, ids: Vec<String>, budget: Option<Duration>) -> Run {
        if ids.is_empty() {
            return Run::default();
        }
        let batch = self.store.compact_docs(&ids, deadline(budget));
        settle(&mut self.dirty, &ids, batch)
    }
}

fn deadline(budget: Option<Duration>) -> Option<Instant> {
    budget.map(|b| Instant::now() + b)
}

fn due_ids(waiting: &HashMap<String, Instant>, now: Instant, delay: Duration) -> Vec<String> {
    let mut due: Vec<(&String, &Instant)> = waiting
        .iter()
        .filter(|(_, last)| now.saturating_duration_since(**last) >= delay)
        .collect();
    due.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    due.into_iter().map(|(id, _)| id.clone()).collect()
}

fn settle(waiting: &mut HashMap<String, Instant>, ids: &[String], batch: Result<Batch>) -> Run {
    let batch = match batch {
        Ok(batch) => batch,
        Err(e) => return Run::failed(&ids[0], e),
    };
    for id in &ids[..batch.visited] {
        waiting.remove(id);
    }
    Run {
        done: batch.visited - batch.errors.len(),
        remaining: ids.len() - batch.visited,
        errors: batch.errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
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

        assert_eq!(
            hub.compact_idle(t0 + Duration::from_secs(4), idle, WORK_BUDGET)
                .done,
            0
        );
        assert_eq!(hub.store().pending_updates(ID).unwrap(), 2);

        assert_eq!(
            hub.compact_idle(t0 + Duration::from_secs(5), idle, WORK_BUDGET)
                .done,
            1
        );
        assert_eq!(hub.store().pending_updates(ID).unwrap(), 0);
        assert_eq!(
            hub.compact_idle(t0 + Duration::from_secs(60), idle, WORK_BUDGET)
                .done,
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
        assert_eq!(hub.compact_all().done, 2);
        assert_eq!(hub.store().pending_updates(ID).unwrap(), 0);
        assert_eq!(hub.store().pending_updates(other).unwrap(), 0);
        assert_eq!(hub.compact_all().done, 0);
    }

    #[test]
    fn work_stops_at_its_budget_and_picks_up_the_newest_docs_first() {
        let mut hub = hub();
        let t0 = Instant::now();
        let ids: Vec<String> = (0..5).map(|i| format!("doc-{i}")).collect();
        for (i, id) in ids.iter().enumerate() {
            let at = t0 + Duration::from_millis(i as u64);
            hub.apply_update_at(id, &update_with_text("x"), None, at)
                .unwrap();
        }
        let later = t0 + Duration::from_secs(10);
        let run = hub.compact_idle(later, Duration::ZERO, Duration::ZERO);
        assert_eq!((run.done, run.remaining), (1, 4));
        assert_eq!(hub.store().pending_updates(&ids[4]).unwrap(), 0);
        assert_eq!(hub.store().pending_updates(&ids[3]).unwrap(), 1);

        let run = hub.index_idle(later, Duration::ZERO, Duration::ZERO);
        assert_eq!((run.done, run.remaining), (1, 4));
        assert_eq!(hub.store().index_queue().unwrap(), ids[..4]);

        assert_eq!(hub.index_pending().done, 4);
        assert_eq!(hub.compact_all().done, 4);
        assert_eq!(hub.index_pending().done, 0);
    }

    #[test]
    fn one_unreadable_doc_does_not_hold_up_the_others() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        let mut hub = DocHub::new(DocStore::open(&path).unwrap());
        let ids = ["doc-a", "doc-b", "doc-c"];
        for id in ids {
            hub.apply_update(id, &update_with_text("x"), None).unwrap();
        }
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(
                "UPDATE doc_updates SET data = x'ffff' WHERE doc_id = 'doc-b'",
                [],
            )
            .unwrap();

        let run = hub.compact_all();
        assert_eq!((run.done, run.errors.len()), (2, 1));
        assert_eq!(run.errors[0].0, "doc-b");
        assert_eq!(hub.store().pending_updates("doc-a").unwrap(), 0);
        assert_eq!(hub.store().pending_updates("doc-c").unwrap(), 0);

        let run = hub.index_pending();
        assert_eq!((run.done, run.errors.len()), (2, 1));
        assert_eq!(hub.compact_all().errors.len(), 0);
    }

    #[test]
    fn reports_changed_docs_once() {
        let mut hub = hub();
        let other = "0199a0c4-0000-7000-8000-0000000000b2";
        hub.apply_update(ID, &update_with_text("a"), None).unwrap();
        hub.apply_update(ID, &update_with_text("b"), None).unwrap();
        hub.delete(other).unwrap();
        let changed = hub.take_changed();
        assert_eq!(changed, HashSet::from([ID.to_owned(), other.to_owned()]));
        assert!(hub.take_changed().is_empty());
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
        assert_eq!(hub.compact_all().done, 0);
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
            hub.compact_all();
            hub.apply_update(ID, &type_text(6, " and logged"), Some("editor"))
                .unwrap();
        }

        let mut hub = DocHub::new(DocStore::open(&path).unwrap());
        let (listener, _) = recorder();
        let state = hub.open(ID, "editor", listener).unwrap();
        assert_eq!(text_of_state(&state), "folded and logged");
    }

    #[test]
    fn the_observer_sees_every_stored_update_with_its_origin() {
        let mut hub = hub();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        hub.set_observer(Some(Box::new(move |doc, update, origin| {
            sink.lock()
                .unwrap()
                .push((doc.to_owned(), update.to_vec(), origin.map(str::to_owned)));
        })));
        let update = update_with_text("x");
        hub.apply_update(ID, &update, Some("editor")).unwrap();
        hub.apply_update(ID, &update, None).unwrap();
        assert!(hub.apply_update(ID, &[0xff], None).is_err());
        assert_eq!(
            *seen.lock().unwrap(),
            vec![
                (ID.to_owned(), update.clone(), Some("editor".to_owned())),
                (ID.to_owned(), update, None),
            ]
        );
        hub.set_observer(None);
        hub.apply_update(ID, &update_with_text("y"), None).unwrap();
        assert_eq!(seen.lock().unwrap().len(), 2);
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
