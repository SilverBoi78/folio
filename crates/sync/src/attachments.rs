use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;

use folio_core::extract;
use tokio::sync::mpsc::{self, UnboundedSender};
use tokio::time::{Instant, sleep_until};

use crate::engine::{Command, Event, Host, lock};
use crate::{Client, Error, SharedHub};

const SETTLE: Duration = Duration::from_secs(1);
const RETRY_SOON: Duration = Duration::from_secs(15);
const RETRY_LATER: Duration = Duration::from_secs(300);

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
    tokio::spawn(async move {
        let mut queue: BTreeMap<(String, String), Pending> = BTreeMap::new();
        let mut reported: HashMap<String, usize> = HashMap::new();
        loop {
            let next = queue.values().map(|p| p.due).min();
            tokio::select! {
                job = rx.recv() => match job {
                    None | Some(Job::Stop) => return,
                    Some(Job::Forget { workspace }) => {
                        queue.retain(|(ws, _), _| *ws != workspace);
                        reported.remove(&workspace);
                    }
                    Some(Job::Check { workspace, hub, doc, can_upload }) => {
                        queue.insert((workspace, doc), Pending {
                            due: Instant::now() + SETTLE,
                            hub,
                            can_upload,
                            uploads: can_upload,
                        });
                    }
                },
                _ = sleep_until(next.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600))), if next.is_some() => {
                    let now = Instant::now();
                    let due: Vec<(String, String)> = queue
                        .iter()
                        .filter(|(_, p)| p.due <= now)
                        .map(|(k, _)| k.clone())
                        .collect();
                    for key in due {
                        let Some(pending) = queue.remove(&key) else { continue };
                        let (workspace, doc) = &key;
                        let (retry, uploads) = process(&client, &host, workspace, doc, &pending).await;
                        if let Some(retry) = retry {
                            queue.insert(key, Pending { due: Instant::now() + retry, uploads, ..pending });
                        }
                    }
                }
            }
            let mut counts: HashMap<String, usize> = HashMap::new();
            for ((workspace, _), pending) in &queue {
                *counts.entry(workspace.clone()).or_default() += usize::from(pending.uploads);
            }
            for workspace in reported.keys().cloned().collect::<Vec<_>>() {
                counts.entry(workspace).or_default();
            }
            for (workspace, uploads) in counts {
                if reported.get(&workspace) != Some(&uploads) {
                    reported.insert(workspace.clone(), uploads);
                    let _ = engine.send(Command::Pending { workspace, uploads });
                }
            }
        }
    });
    tx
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
            Ok(None) => work.downloads.push(id),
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

fn log(message: &str) {
    eprintln!("folio-sync: {message}");
}
