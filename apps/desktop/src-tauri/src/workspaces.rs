use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use folio_core::{DocHub, DocStore, Repair};
use folio_protocol::api::{Role, User, WorkspaceSummary};
use folio_sync::{SharedHub, Status};
use serde::{Deserialize, Serialize};

use crate::MIRROR_FOLDER_KEY;
use crate::commands::{CommandError, CommandResult};
use crate::mirror::Mirror;

pub const LOCAL_NAME: &str = "My Notes";
const REGISTRY_FILE: &str = "accounts.json";
const ACCOUNTS_DIR: &str = "accounts";
const REMOVED_DIR: &str = "removed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Local,
    Shared,
}

pub struct WorkspaceState {
    pub id: String,
    pub kind: Kind,
    pub hub: SharedHub,
    pub mirror: Mutex<Option<Mirror>>,
    pub meta: Mutex<SharedMeta>,
    pub index_changed: AtomicBool,
}

#[derive(Debug, Clone)]
pub struct SharedMeta {
    pub name: String,
    pub role: Role,
    pub account: Option<String>,
    pub status: Option<Status>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInfo {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub role: Role,
    pub account_id: Option<String>,
    pub server: Option<String>,
    pub user: Option<User>,
    pub status: Option<Status>,
}

impl WorkspaceState {
    pub fn open(id: &str, kind: Kind, store: DocStore, meta: SharedMeta) -> Self {
        let mirror = match store
            .setting(MIRROR_FOLDER_KEY)
            .ok()
            .flatten()
            .filter(|f| !f.is_empty())
        {
            Some(folder) => match Mirror::open(&folder) {
                Ok(mirror) => Some(mirror),
                Err(e) => {
                    eprintln!("folio: couldn't open the mirror folder {folder}: {e}");
                    None
                }
            },
            None => None,
        };
        Self {
            id: id.to_owned(),
            kind,
            hub: Arc::new(Mutex::new(DocHub::new(store))),
            mirror: Mutex::new(mirror),
            meta: Mutex::new(meta),
            index_changed: AtomicBool::new(false),
        }
    }

    pub fn hub(&self) -> CommandResult<MutexGuard<'_, DocHub>> {
        self.hub.lock().map_err(|_| CommandError::StorePoisoned)
    }

    pub fn meta(&self) -> SharedMeta {
        self.meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub fn update_meta(&self, f: impl FnOnce(&mut SharedMeta)) {
        f(&mut self
            .meta
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner));
    }

    pub fn name(&self) -> String {
        self.meta().name
    }

    pub fn check_writable(&self) -> CommandResult<()> {
        if self.meta().role.can_edit() {
            Ok(())
        } else {
            Err(CommandError::ReadOnly)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AccountRecord {
    pub id: String,
    pub server: String,
    pub server_name: String,
    pub user: User,
    #[serde(default)]
    pub admin: bool,
    #[serde(default)]
    pub workspaces: Vec<WorkspaceSummary>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    #[serde(default)]
    pub accounts: Vec<AccountRecord>,
}

impl Registry {
    pub fn load(data_dir: &Path) -> (Registry, Option<String>) {
        let path = data_dir.join(REGISTRY_FILE);
        let Ok(bytes) = fs::read(&path) else {
            return (Registry::default(), None);
        };
        match serde_json::from_slice(&bytes) {
            Ok(registry) => (registry, None),
            Err(e) => {
                eprintln!("folio: {REGISTRY_FILE} is unreadable, starting without accounts: {e}");
                let aside = data_dir.join(format!(
                    "{REGISTRY_FILE}.damaged-{}",
                    folio_core::time::now_ms()
                ));
                let kept = fs::rename(&path, &aside).is_ok();
                let mut notice = "Folio couldn't read its list of servers and accounts, so shared workspaces are \
                     hidden for now. Sign in to your servers again to get them back."
                    .to_owned();
                if kept {
                    notice.push_str(&format!(
                        " The unreadable file was kept as {}.",
                        aside.display()
                    ));
                }
                (Registry::default(), Some(notice))
            }
        }
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        folio_core::fsutil::write_atomic(
            &data_dir.join(REGISTRY_FILE),
            &serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?,
        )
    }

    pub fn account(&self, id: &str) -> Option<&AccountRecord> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn account_mut(&mut self, id: &str) -> Option<&mut AccountRecord> {
        self.accounts.iter_mut().find(|a| a.id == id)
    }

    pub fn synced(&self) -> Vec<(String, WorkspaceSummary)> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for account in &self.accounts {
            for ws in &account.workspaces {
                if seen.insert(ws.id.clone()) {
                    out.push((account.id.clone(), ws.clone()));
                }
            }
        }
        out
    }

    pub fn owner_of(&self, workspace: &str) -> Option<&AccountRecord> {
        self.accounts
            .iter()
            .find(|a| a.workspaces.iter().any(|w| w.id == workspace))
    }
}

pub fn store_path(data_dir: &Path, account: &str, workspace: &str) -> PathBuf {
    data_dir
        .join(ACCOUNTS_DIR)
        .join(account)
        .join(format!("{workspace}.db"))
}

pub fn open_store(
    data_dir: &Path,
    account: &str,
    workspace: &str,
) -> folio_core::Result<(DocStore, Option<Repair>)> {
    let path = store_path(data_dir, account, workspace);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    DocStore::open_checked(path)
}

pub fn repair_notice(name: &str, shared: bool, repair: &Repair) -> String {
    let outcome = if repair.lost == 0 {
        "Nothing was lost."
    } else if repair.recovered == 0 {
        "None of it could be read."
    } else {
        "Some recent changes couldn't be read and may be missing."
    };
    let server = if shared {
        " Everything that reached the server will sync back."
    } else {
        ""
    };
    format!(
        "Folio found damage in the saved copy of “{name}” and repaired it. {outcome}{server} \
         The damaged file was kept as {}.",
        repair.damaged_copy.display()
    )
}

pub fn sweep_removed(data_dir: &Path, registry: &Registry) {
    let root = data_dir.join(ACCOUNTS_DIR);
    let Ok(accounts) = fs::read_dir(&root) else {
        return;
    };
    let keep: HashMap<&str, HashSet<String>> = registry
        .accounts
        .iter()
        .map(|a| {
            (
                a.id.as_str(),
                a.workspaces
                    .iter()
                    .map(|w| format!("{}.db", w.id))
                    .collect(),
            )
        })
        .collect();
    let stamp = folio_core::time::now_ms();
    for account in accounts.flatten() {
        let name = account.file_name().to_string_lossy().into_owned();
        if name == REMOVED_DIR || !account.path().is_dir() {
            continue;
        }
        let kept = keep.get(name.as_str());
        let Ok(files) = fs::read_dir(account.path()) else {
            continue;
        };
        for file in files.flatten() {
            let file_name = file.file_name().to_string_lossy().into_owned();
            if file_name.contains(".damaged-") {
                continue;
            }
            let db = file_name
                .strip_suffix("-wal")
                .or_else(|| file_name.strip_suffix("-shm"))
                .unwrap_or(&file_name);
            if kept.is_some_and(|k| k.contains(db)) {
                continue;
            }
            let dest = root.join(REMOVED_DIR).join(format!("{stamp}-{name}"));
            if fs::create_dir_all(&dest).is_ok()
                && let Err(e) = fs::rename(file.path(), dest.join(&file_name))
            {
                eprintln!("folio: couldn't set aside {}: {e}", file.path().display());
            }
        }
        if kept.is_none() {
            let _ = fs::remove_dir(account.path());
        }
    }
}

pub struct Workspaces {
    map: RwLock<HashMap<String, Arc<WorkspaceState>>>,
}

impl Workspaces {
    pub fn new(local: WorkspaceState) -> Self {
        let mut map = HashMap::new();
        map.insert(local.id.clone(), Arc::new(local));
        Self {
            map: RwLock::new(map),
        }
    }

    pub fn get(&self, id: &str) -> CommandResult<Arc<WorkspaceState>> {
        self.map
            .read()
            .map_err(|_| CommandError::StorePoisoned)?
            .get(id)
            .cloned()
            .ok_or_else(|| CommandError::UnknownWorkspace(id.to_owned()))
    }

    pub fn find(&self, id: &str) -> Option<Arc<WorkspaceState>> {
        self.map.read().ok()?.get(id).cloned()
    }

    pub fn all(&self) -> Vec<Arc<WorkspaceState>> {
        let mut all: Vec<Arc<WorkspaceState>> = self
            .map
            .read()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        all.sort_by(|a, b| {
            (a.kind == Kind::Shared, a.name()).cmp(&(b.kind == Kind::Shared, b.name()))
        });
        all
    }

    pub fn insert(&self, ws: WorkspaceState) -> Arc<WorkspaceState> {
        let ws = Arc::new(ws);
        if let Ok(mut map) = self.map.write() {
            map.insert(ws.id.clone(), ws.clone());
        }
        ws
    }

    pub fn remove(&self, id: &str) -> Option<Arc<WorkspaceState>> {
        self.map.write().ok()?.remove(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: &str, workspaces: &[&str]) -> AccountRecord {
        AccountRecord {
            id: id.into(),
            server: "https://notes.example.com".into(),
            server_name: "Notes".into(),
            user: User {
                id: format!("u-{id}"),
                username: id.into(),
                name: id.into(),
            },
            admin: false,
            workspaces: workspaces
                .iter()
                .map(|w| WorkspaceSummary {
                    id: (*w).into(),
                    name: format!("WS {w}"),
                    role: Role::Editor,
                })
                .collect(),
        }
    }

    #[test]
    fn the_registry_round_trips_and_lists_each_workspace_once() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Registry::load(dir.path()).0.accounts.is_empty());
        let registry = Registry {
            accounts: vec![record("a", &["w1", "w2"]), record("b", &["w2", "w3"])],
        };
        registry.save(dir.path()).unwrap();
        let (loaded, problem) = Registry::load(dir.path());
        assert_eq!(problem, None);
        assert_eq!(loaded.accounts, registry.accounts);
        let synced: Vec<(String, String)> = loaded
            .synced()
            .into_iter()
            .map(|(a, w)| (a, w.id))
            .collect();
        assert_eq!(
            synced,
            [
                ("a".into(), "w1".into()),
                ("a".into(), "w2".into()),
                ("b".into(), "w3".into())
            ]
        );
        assert_eq!(loaded.owner_of("w3").unwrap().id, "b");
    }

    #[test]
    fn stores_of_workspaces_no_longer_listed_are_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path();
        drop(open_store(data, "a", "w1").unwrap());
        drop(open_store(data, "a", "w2").unwrap());
        drop(open_store(data, "gone", "w9").unwrap());
        let registry = Registry {
            accounts: vec![record("a", &["w1"])],
        };
        sweep_removed(data, &registry);
        assert!(store_path(data, "a", "w1").is_file());
        assert!(!store_path(data, "a", "w2").exists());
        assert!(!data.join("accounts/gone").exists());
        let removed: Vec<String> = fs::read_dir(data.join("accounts/removed"))
            .unwrap()
            .flatten()
            .flat_map(|d| fs::read_dir(d.path()).unwrap().flatten())
            .map(|f| f.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".db"))
            .collect();
        let mut removed = removed;
        removed.sort();
        assert_eq!(removed, ["w2.db", "w9.db"]);
    }
}
