use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use folio_core::extract;
use folio_core::hub::lock;
use tokio::sync::mpsc::{self, UnboundedSender};

use crate::engine::{Command, Event, Host};
use crate::platform::{self, Instant, log, sleep, sleep_until};
use crate::{Client, Error, SharedHub};

const SETTLE: Duration = Duration::from_secs(1);
const RETRY_SOON: Duration = Duration::from_secs(15);
const RETRY_LATER: Duration = Duration::from_secs(300);
const CHECKS_IN_A_ROW: usize = 100;

pub(crate) enum Job {
    Check {
        workspace: String,
        hub: SharedHub,
        doc: String,
        can_upload: bool,
    },
    Forget {
        workspace: String,
    },
    Stop,
}

struct Pending {
    due: Instant,
    hub: SharedHub,
    can_upload: bool,
    uploads: bool,
}

type Key = (String, String);

#[derive(Default)]
struct Queue {
    items: HashMap<Key, Pending>,
    order: BTreeSet<(Instant, Key)>,
    uploads: HashMap<String, usize>,
}

impl Queue {
    fn insert(&mut self, key: Key, pending: Pending) {
        self.remove(&key);
        self.order.insert((pending.due, key.clone()));
        if pending.uploads {
            *self.uploads.entry(key.0.clone()).or_default() += 1;
        }
        self.items.insert(key, pending);
    }

    fn remove(&mut self, key: &Key) -> Option<Pending> {
        let pending = self.items.remove(key)?;
        self.order.remove(&(pending.due, key.clone()));
        if pending.uploads
            && let Some(count) = self.uploads.get_mut(&key.0)
        {
            *count -= 1;
        }
        Some(pending)
    }

    fn next_due(&self) -> Option<Instant> {
        self.order.first().map(|(due, _)| *due)
    }

    fn pop_due(&mut self, now: Instant) -> Option<(Key, Pending)> {
        let (due, key) = self.order.first()?;
        if *due > now {
            return None;
        }
        let key = key.clone();
        let pending = self.remove(&key)?;
        Some((key, pending))
    }

    fn forget(&mut self, workspace: &str) {
        self.items.retain(|(ws, _), _| ws != workspace);
        self.order.retain(|(_, (ws, _))| ws != workspace);
        self.uploads.remove(workspace);
    }

    fn uploads(&self, workspace: &str) -> usize {
        self.uploads.get(workspace).copied().unwrap_or(0)
    }
}

#[derive(Default)]
struct Work {
    uploads: Vec<String>,
    downloads: Vec<String>,
}

pub(crate) fn spawn(
    client: Client,
    host: Arc<dyn Host>,
    engine: UnboundedSender<Command>,
) -> UnboundedSender<Job> {
    let (tx, mut rx) = mpsc::unbounded_channel::<Job>();
    platform::spawn(async move {
        let mut queue = Queue::default();
        let mut reported: HashMap<String, usize> = HashMap::new();
        let mut checked = 0usize;
        loop {
            let next = queue.next_due();
            let touched = tokio::select! {
                biased;
                job = rx.recv() => match job {
                    None | Some(Job::Stop) => return,
                    Some(Job::Forget { workspace }) => {
                        queue.forget(&workspace);
                        reported.remove(&workspace);
                        continue;
                    }
                    Some(Job::Check { workspace, hub, doc, can_upload }) => {
                        queue.insert((workspace.clone(), doc), Pending {
                            due: Instant::now() + SETTLE,
                            hub,
                            can_upload,
                            uploads: can_upload,
                        });
                        workspace
                    }
                },
                () = wait_until(next, checked), if next.is_some() => {
                    let Some((key, pending)) = queue.pop_due(Instant::now()) else {
                        continue;
                    };
                    checked += 1;
                    let (workspace, doc) = &key;
                    let (retry, uploads) = process(&client, &host, workspace, doc, &pending).await;
                    let workspace = workspace.clone();
                    if let Some(retry) = retry {
                        queue.insert(key, Pending { due: Instant::now() + retry, uploads, ..pending });
                    }
                    workspace
                }
            };
            let uploads = queue.uploads(&touched);
            if reported.get(&touched).copied().unwrap_or(0) != uploads {
                reported.insert(touched.clone(), uploads);
                let _ = engine.send(Command::Pending {
                    workspace: touched,
                    uploads,
                });
            }
        }
    });
    tx
}

async fn wait_until(due: Option<Instant>, checked: usize) {
    if checked.is_multiple_of(CHECKS_IN_A_ROW) {
        sleep(Duration::ZERO).await;
    }
    if let Some(due) = due.filter(|due| *due > Instant::now()) {
        sleep_until(due).await;
    }
}

fn scan(hub: &SharedHub, doc: &str, host: &Arc<dyn Host>) -> Work {
    let store = host.attachments();
    let hub = lock(hub);
    let Ok(loaded) = hub.store().load(doc) else {
        return Work::default();
    };
    let mut work = Work::default();
    for id in extract::attachment_ids(&loaded) {
        match store.mime(&id) {
            Ok(Some(_)) => {
                if !hub.store().attachment_synced(&id).unwrap_or(false) {
                    work.uploads.push(id);
                }
            }
            Ok(None) if host.keeps_images() => work.downloads.push(id),
            Ok(None) => {}
            Err(_) => {}
        }
    }
    work
}

async fn process(
    client: &Client,
    host: &Arc<dyn Host>,
    workspace: &str,
    doc: &str,
    pending: &Pending,
) -> (Option<Duration>, bool) {
    let work = scan(&pending.hub, doc, host);
    let store = host.attachments();
    let mut retry: Option<Duration> = None;
    let mut later = |d: Duration| retry = Some(retry.map_or(d, |r| r.min(d)));

    for id in work.downloads {
        match client.get_attachment(workspace, &id).await {
            Ok(Some(bytes)) => match store.put(&bytes) {
                Ok(stored) if stored.id == id => {
                    let _ = lock(&pending.hub).store().mark_attachment_synced(&id);
                    host.event(Event::AttachmentReady { id });
                }
                Ok(_) => log(&format!("the server sent the wrong bytes for {id}")),
                Err(e) => log(&format!("couldn't store {id}: {e}")),
            },
            Ok(None) => later(RETRY_SOON),
            Err(Error::Network(_)) => later(RETRY_SOON),
            Err(e) => {
                log(&format!("couldn't download {id}: {e}"));
                later(RETRY_LATER);
            }
        }
    }

    if !pending.can_upload {
        return (retry, false);
    }
    let mut uploads_left = false;
    for id in work.uploads {
        let uploaded = match client.has_attachment(workspace, &id).await {
            Ok(true) => Ok(()),
            Ok(false) => match store.get(&id) {
                Ok(Some((bytes, _))) => client.put_attachment(workspace, &id, bytes).await,
                Ok(None) => continue,
                Err(e) => {
                    log(&format!("couldn't read {id}: {e}"));
                    continue;
                }
            },
            Err(e) => Err(e),
        };
        match uploaded {
            Ok(()) => {
                let _ = lock(&pending.hub).store().mark_attachment_synced(&id);
            }
            Err(Error::Network(_)) => {
                uploads_left = true;
                later(RETRY_SOON);
            }
            Err(e) => {
                host.event(Event::Problem {
                    workspace: workspace.to_owned(),
                    message: format!("An image couldn't be uploaded: {e}"),
                });
                later(RETRY_LATER);
            }
        }
    }
    (retry, uploads_left)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use folio_core::{DocHub, DocStore};

    use super::*;

    fn pending(due: Instant, uploads: bool) -> Pending {
        Pending {
            due,
            hub: Arc::new(Mutex::new(DocHub::new(DocStore::open_in_memory().unwrap()))),
            can_upload: uploads,
            uploads,
        }
    }

    fn key(workspace: &str, doc: &str) -> Key {
        (workspace.to_owned(), doc.to_owned())
    }

    #[test]
    fn the_queue_hands_out_the_earliest_doc_and_counts_uploads() {
        let t0 = Instant::now();
        let later = t0 + Duration::from_secs(5);
        let mut queue = Queue::default();
        queue.insert(key("a", "one"), pending(later, true));
        queue.insert(key("a", "two"), pending(t0, true));
        queue.insert(key("b", "one"), pending(t0, false));
        assert_eq!((queue.uploads("a"), queue.uploads("b")), (2, 0));

        queue.insert(key("a", "two"), pending(later, false));
        assert_eq!(queue.uploads("a"), 1);
        assert_eq!(queue.pop_due(t0).unwrap().0, key("b", "one"));
        assert!(queue.pop_due(t0).is_none());
        assert_eq!(queue.next_due(), Some(later));

        queue.forget("a");
        assert_eq!(queue.uploads("a"), 0);
        assert!(queue.next_due().is_none() && queue.items.is_empty());
    }
}
