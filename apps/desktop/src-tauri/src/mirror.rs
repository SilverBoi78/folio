use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use folio_core::blocks;
use folio_core::export::{self, Databases, Format, Images, Rendered};
use folio_core::hub::lock;
use folio_core::layout::{ATTACHMENTS_DIR, Layout, sanitize};
use folio_core::{AttachmentStore, DocHub};
use serde::{Deserialize, Serialize};

pub const MANIFEST: &str = ".folio-mirror.json";
const STAGING: &str = ".folio-mirror-staging";
pub const QUIET: Duration = Duration::from_secs(1);
pub const MAX_DELAY: Duration = Duration::from_secs(5);
pub const RETRY: Duration = Duration::from_secs(15);
const MAX_CONFLICTS: usize = 20;
const PAGES_PER_LOCK: usize = 50;

#[derive(Debug, thiserror::Error)]
pub enum MirrorError {
    #[error("choose an empty folder, or one Folio already mirrors to")]
    NotEmpty,
    #[error("the mirror folder {0} isn't there. Is the drive plugged in?")]
    Missing(String),
    #[error(transparent)]
    Core(#[from] folio_core::Error),
    #[error("{}", folio_core::fsutil::describe_io(.0))]
    Io(#[from] std::io::Error),
}

type MirrorResult<T> = Result<T, MirrorError>;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct Manifest {
    version: u32,
    pages: BTreeMap<String, Tracked>,
    attachments: BTreeSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Tracked {
    path: String,
    hash: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Snapshot {
    path: String,
    title: String,
    icon: String,
    created_at: i64,
    rows: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorStatus {
    pub folder: Option<String>,
    pub last_synced: Option<i64>,
    pub pages: usize,
    pub error: Option<String>,
    pub conflicts: Vec<String>,
}

pub struct Plan {
    writes: Vec<(String, String, String)>,
    moves: Vec<(String, String, String)>,
    removes: Vec<(String, String)>,
    attachments: BTreeMap<String, String>,
    pages: usize,
}

pub struct Mirror {
    root: PathBuf,
    manifest: Manifest,
    snapshots: HashMap<String, Snapshot>,
    labels: HashMap<String, (String, String)>,
    deps: HashMap<String, BTreeSet<String>>,
    doc_deps: HashMap<String, BTreeSet<String>>,
    images: HashMap<String, BTreeSet<String>>,
    mimes: HashMap<String, &'static str>,
    pending: HashSet<String>,
    first_change: Option<Instant>,
    last_change: Option<Instant>,
    full: bool,
    retry_at: Option<Instant>,
    status: MirrorStatus,
}

impl Mirror {
    pub fn open(root: impl Into<PathBuf>) -> MirrorResult<Self> {
        let root = root.into();
        let manifest = read_manifest(&root)?;
        let status = MirrorStatus {
            folder: Some(root.display().to_string()),
            ..MirrorStatus::default()
        };
        Ok(Self {
            root,
            manifest,
            snapshots: HashMap::new(),
            labels: HashMap::new(),
            deps: HashMap::new(),
            doc_deps: HashMap::new(),
            images: HashMap::new(),
            mimes: HashMap::new(),
            pending: HashSet::new(),
            first_change: None,
            last_change: None,
            full: true,
            retry_at: None,
            status,
        })
    }

    pub fn check_folder(root: &Path) -> MirrorResult<()> {
        if root.join(MANIFEST).is_file() {
            return Ok(());
        }
        let mut entries = fs::read_dir(root)?;
        if entries.next().is_some() {
            return Err(MirrorError::NotEmpty);
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn status(&self) -> &MirrorStatus {
        &self.status
    }

    pub fn note_changes(&mut self, ids: impl IntoIterator<Item = String>, now: Instant) {
        let before = self.pending.len();
        self.pending.extend(ids);
        if self.pending.len() > before {
            self.last_change = Some(now);
            self.first_change.get_or_insert(now);
        }
    }

    pub fn has_work(&self) -> bool {
        self.full || !self.pending.is_empty()
    }

    pub fn is_due(&self, now: Instant) -> bool {
        if self.retry_at.is_some_and(|at| now < at) {
            return false;
        }
        if self.full {
            return true;
        }
        match (self.first_change, self.last_change) {
            (Some(first), Some(last)) => {
                now.saturating_duration_since(last) >= QUIET
                    || now.saturating_duration_since(first) >= MAX_DELAY
            }
            _ => false,
        }
    }

    pub fn plan(
        &mut self,
        hub: &Mutex<DocHub>,
        attachments: &AttachmentStore,
        workspace_id: &str,
    ) -> MirrorResult<Plan> {
        if !self.root.is_dir() {
            return Err(MirrorError::Missing(self.root.display().to_string()));
        }
        if self.full && self.manifest.pages.is_empty() {
            self.manifest = read_manifest(&self.root)?;
        }
        let entries = export::load_entries(lock(hub).store(), workspace_id)?;
        let map = export::entry_map(&entries);
        let layout = Layout::plan(&entries, &[ATTACHMENTS_DIR]);
        let images = Images::resume(attachments, std::mem::take(&mut self.mimes));

        let labels: HashMap<String, (String, String)> = entries
            .iter()
            .map(|e| {
                let label = match layout.get(&e.id) {
                    Some(page) => (page.wiki.clone(), page.title.clone()),
                    None => (sanitize(&e.title), e.title.clone()),
                };
                (e.id.clone(), label)
            })
            .collect();
        let relabeled: HashSet<&String> = labels
            .keys()
            .chain(self.labels.keys())
            .filter(|id| labels.get(*id) != self.labels.get(*id))
            .collect();

        let full = std::mem::take(&mut self.full);
        let mut render: BTreeSet<String> = BTreeSet::new();
        for page in layout.pages() {
            let is_database = map.get(&page.id).is_some_and(|e| e.kind == "database");
            let snapshot = Snapshot {
                path: page.path("md"),
                title: page.title.clone(),
                icon: page.icon.clone(),
                created_at: page.created_at,
                rows: if is_database {
                    layout.children(page).map(|c| c.id.clone()).collect()
                } else {
                    Vec::new()
                },
            };
            let changed = self.snapshots.get(&page.id) != Some(&snapshot);
            let linked = self
                .deps
                .get(&page.id)
                .is_some_and(|deps| deps.iter().any(|d| relabeled.contains(d)));
            let reads_changed = self
                .doc_deps
                .get(&page.id)
                .is_some_and(|docs| docs.iter().any(|d| self.pending.contains(d)));
            let unwritten = !self.manifest.pages.contains_key(&page.id);
            if full
                || changed
                || linked
                || reads_changed
                || unwritten
                || self.pending.contains(&page.id)
            {
                render.insert(page.id.clone());
            }
            self.snapshots.insert(page.id.clone(), snapshot);
        }
        self.pending.clear();
        self.first_change = None;
        self.last_change = None;
        self.labels = labels;
        self.snapshots.retain(|id, _| layout.get(id).is_some());
        self.deps.retain(|id, _| layout.get(id).is_some());
        self.doc_deps.retain(|id, _| layout.get(id).is_some());
        self.images.retain(|id, _| layout.get(id).is_some());

        let mut writes = Vec::new();
        let render: Vec<String> = render.into_iter().collect();
        for batch in render.chunks(PAGES_PER_LOCK) {
            let hub = lock(hub);
            let databases = Databases::new(hub.store());
            for id in batch {
                let page = layout.get(id).expect("rendered pages are in the layout");
                let body = blocks::read_page(&hub.store().load(id)?);
                let Rendered {
                    text,
                    images: used,
                    links,
                    docs,
                } = export::render_in_layout(
                    &layout,
                    &map,
                    page,
                    body,
                    Format::Markdown,
                    &images,
                    &databases,
                )?;
                self.deps.insert(id.clone(), links);
                self.doc_deps.insert(id.clone(), docs);
                self.images.insert(id.clone(), used);
                writes.push((id.clone(), page.path("md"), text));
            }
        }

        let mut moves = Vec::new();
        for page in layout.pages() {
            if let Some(tracked) = self.manifest.pages.get(&page.id) {
                let path = page.path("md");
                if tracked.path != path {
                    moves.push((page.id.clone(), tracked.path.clone(), path));
                }
            }
        }
        let removes = self
            .manifest
            .pages
            .iter()
            .filter(|(id, _)| layout.get(id).is_none())
            .map(|(id, t)| (id.clone(), t.path.clone()))
            .collect();
        let attachments = self
            .images
            .values()
            .flatten()
            .filter(|id| images.mime(id).is_some())
            .map(|id| (images.file_name(id), id.clone()))
            .collect();
        self.mimes = images.into_known();
        Ok(Plan {
            writes,
            moves,
            removes,
            attachments,
            pages: layout.len(),
        })
    }

    pub fn apply(&mut self, plan: Plan, attachments: &AttachmentStore) -> MirrorResult<()> {
        if !self.root.is_dir() {
            return Err(MirrorError::Missing(self.root.display().to_string()));
        }
        let mut conflicts = BTreeSet::new();
        let mut emptied: BTreeSet<PathBuf> = BTreeSet::new();

        for (id, path) in plan.removes {
            let target = self.root.join(&path);
            let tracked = self.manifest.pages.remove(&id);
            let unchanged = fs::read(&target)
                .ok()
                .zip(tracked)
                .is_some_and(|(bytes, t)| blake3::hash(&bytes).to_hex().as_str() == t.hash);
            if unchanged {
                fs::remove_file(&target)?;
                emptied.insert(target.parent().unwrap_or(&self.root).to_path_buf());
            }
        }

        let staging = self.root.join(STAGING);
        let mut staged = Vec::new();
        for (id, from, to) in plan.moves {
            let source = self.root.join(&from);
            emptied.insert(source.parent().unwrap_or(&self.root).to_path_buf());
            if source.is_file() {
                fs::create_dir_all(&staging)?;
                let parked = staging.join(format!("{id}.md"));
                fs::rename(&source, &parked)?;
                staged.push((id, parked, to));
            } else {
                self.manifest.pages.remove(&id);
            }
        }
        for (id, parked, to) in staged {
            let target = self.root.join(&to);
            if target.exists() {
                conflicts.insert(to);
                fs::remove_file(&parked)?;
                self.manifest.pages.remove(&id);
                continue;
            }
            create_parent(&target)?;
            fs::rename(&parked, &target)?;
            if let Some(tracked) = self.manifest.pages.get_mut(&id) {
                tracked.path = to;
            }
        }
        if staging.is_dir() {
            let _ = fs::remove_dir_all(&staging);
        }

        for (id, path, text) in plan.writes {
            let hash = blake3::hash(text.as_bytes()).to_hex().to_string();
            let target = self.root.join(&path);
            let ours = self.manifest.pages.get(&id).is_some_and(|t| t.path == path);
            if ours && self.manifest.pages[&id].hash == hash && target.is_file() {
                continue;
            }
            if !ours && target.exists() {
                conflicts.insert(path);
                self.manifest.pages.remove(&id);
                continue;
            }
            write_atomic(&target, text.as_bytes())?;
            self.manifest.pages.insert(id, Tracked { path, hash });
        }

        let dir = self.root.join(ATTACHMENTS_DIR);
        for (name, id) in &plan.attachments {
            let target = dir.join(name);
            if !target.exists() {
                fs::create_dir_all(&dir)?;
                fs::copy(attachments.file(id)?, &target)?;
            }
        }
        let stale: Vec<String> = self
            .manifest
            .attachments
            .iter()
            .filter(|name| !plan.attachments.contains_key(*name))
            .cloned()
            .collect();
        for name in stale {
            let _ = fs::remove_file(dir.join(&name));
            emptied.insert(dir.clone());
        }
        self.manifest.attachments = plan.attachments.into_keys().collect();

        for dir in emptied.into_iter().rev() {
            prune_empty(&self.root, &dir);
        }
        self.manifest.version = 1;
        write_atomic(
            &self.root.join(MANIFEST),
            &serde_json::to_vec_pretty(&self.manifest).unwrap_or_default(),
        )?;

        self.retry_at = None;
        self.status = MirrorStatus {
            folder: Some(self.root.display().to_string()),
            last_synced: Some(folio_core::time::now_ms()),
            pages: plan.pages,
            error: None,
            conflicts: conflicts.into_iter().take(MAX_CONFLICTS).collect(),
        };
        Ok(())
    }

    pub fn fail(&mut self, error: &MirrorError, now: Instant) {
        self.full = true;
        self.retry_at = Some(now + RETRY);
        self.status.error = Some(error.to_string());
    }
}

fn read_manifest(root: &Path) -> std::io::Result<Manifest> {
    match fs::read(root.join(MANIFEST)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Manifest::default()),
        Err(e) => Err(e),
    }
}

fn create_parent(path: &Path) -> std::io::Result<()> {
    match path.parent() {
        Some(parent) => fs::create_dir_all(parent),
        None => Ok(()),
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    create_parent(path)?;
    folio_core::fsutil::write_atomic(path, bytes)
}

fn prune_empty(root: &Path, dir: &Path) {
    let mut current = Some(dir);
    while let Some(d) = current {
        if d == root || !d.starts_with(root) || fs::remove_dir(d).is_err() {
            return;
        }
        current = d.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folio_core::blocks::{Block, Inline, PageBody};
    use folio_core::extract::page_entries;
    use folio_core::{DocStore, order_key};
    use std::sync::MutexGuard;
    use yrs::{
        Any, ArrayPrelim, Doc, In, Map, MapPrelim, MapRef, ReadTxn, Transact, TransactionMut,
        XmlFragment,
    };

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nmirror test image";
    const TITLES: &[&str] = &[
        "Notes",
        "notes",
        "Ideas",
        "Plan: 2026",
        "Inbox",
        "Todo?",
        "",
    ];

    struct Env {
        hub: Mutex<DocHub>,
        attachments: AttachmentStore,
        ws: String,
        mirror: Mirror,
        image: String,
        _dir: tempfile::TempDir,
    }

    impl Env {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let store = DocStore::open_in_memory().unwrap();
            let ws = store.local_workspace_id().unwrap();
            let attachments = AttachmentStore::open(dir.path().join("attachments")).unwrap();
            let image = attachments.put(PNG).unwrap().id;
            let root = dir.path().join("mirror");
            fs::create_dir_all(&root).unwrap();
            Mirror::check_folder(&root).unwrap();
            Self {
                hub: Mutex::new(DocHub::new(store)),
                attachments,
                ws,
                mirror: Mirror::open(root).unwrap(),
                image,
                _dir: dir,
            }
        }

        fn hub(&self) -> MutexGuard<'_, DocHub> {
            lock(&self.hub)
        }

        fn edit_meta(&mut self, f: impl FnOnce(&MapRef, &mut TransactionMut)) {
            let doc = self.hub().store().load(&self.ws).unwrap();
            let pages = doc.get_or_insert_map("pages");
            let before = doc.transact().state_vector();
            {
                let mut txn = doc.transact_mut();
                f(&pages, &mut txn);
            }
            let update = doc.transact().encode_state_as_update_v1(&before);
            self.hub()
                .apply_update(&self.ws.clone(), &update, Some("ui"))
                .unwrap();
        }

        fn set_field(&mut self, id: &str, key: &str, value: Any) {
            self.edit_meta(|pages, txn| {
                if let Some(yrs::Out::YMap(entry)) = pages.get(txn, id) {
                    entry.insert(txn, key, value);
                }
            });
        }

        fn create(&mut self, id: &str, title: &str, parent: Option<&str>) {
            self.create_kind(id, title, parent, "page");
        }

        fn create_kind(&mut self, id: &str, title: &str, parent: Option<&str>, kind: &str) {
            let parent: Any = parent.map_or(Any::Null, Any::from);
            self.edit_meta(|pages, txn| {
                pages.insert(
                    txn,
                    id,
                    MapPrelim::from([
                        ("title".to_owned(), Any::from(title)),
                        ("icon".to_owned(), Any::from("")),
                        ("parentId".to_owned(), parent),
                        ("order".to_owned(), Any::from(order_key::key_after(None))),
                        ("kind".to_owned(), Any::from(kind)),
                        ("createdAt".to_owned(), Any::from(1_790_000_000_000.0)),
                        ("trashedAt".to_owned(), Any::Null),
                    ]),
                );
            });
        }

        fn set_content(&mut self, id: &str, blocks: Vec<Block>) {
            let doc = self.hub().store().load(id).unwrap();
            let before = doc.transact().state_vector();
            {
                let root = doc.get_or_insert_xml_fragment("content");
                let mut txn = doc.transact_mut();
                let len = root.len(&txn);
                root.remove_range(&mut txn, 0, len);
            }
            let fresh = Doc::new();
            blocks::write_page(
                &fresh,
                &PageBody {
                    blocks,
                    props: Default::default(),
                },
            );
            let update = fresh
                .transact()
                .encode_state_as_update_v1(&yrs::StateVector::default());
            let _ = before;
            let clear = doc.transact().encode_state_as_update_v1(&before);
            self.hub().apply_update(id, &clear, Some("ui")).unwrap();
            self.hub().apply_update(id, &update, Some("ui")).unwrap();
        }

        fn edit_doc(&mut self, id: &str, f: impl FnOnce(&Doc, &mut TransactionMut)) {
            let doc = self.hub().store().load(id).unwrap();
            doc.get_or_insert_map("schema");
            doc.get_or_insert_map("props");
            let before = doc.transact().state_vector();
            {
                let mut txn = doc.transact_mut();
                f(&doc, &mut txn);
            }
            let update = doc.transact().encode_state_as_update_v1(&before);
            self.hub().apply_update(id, &update, Some("ui")).unwrap();
        }

        fn set_property(
            &mut self,
            db: &str,
            prop: &str,
            name: &str,
            kind: &str,
            options: &[(&str, &str)],
        ) {
            let options: ArrayPrelim = options
                .iter()
                .map(|(id, name)| {
                    In::from(MapPrelim::from_iter([
                        ("id", In::from(Any::from(*id))),
                        ("name", In::from(Any::from(*name))),
                        ("color", In::from(Any::from("blue"))),
                    ]))
                })
                .collect();
            let entry = MapPrelim::from_iter([
                ("name", In::from(Any::from(name))),
                ("type", In::from(Any::from(kind))),
                ("order", In::from(Any::from(prop))),
                ("options", In::from(options)),
            ]);
            self.edit_doc(db, |doc, txn| {
                let schema = txn
                    .get_map("schema")
                    .unwrap_or_else(|| doc.get_or_insert_map("schema"));
                schema.insert(txn, prop, entry);
            });
        }

        fn set_props(&mut self, id: &str, props: Vec<(&str, Any)>) {
            self.edit_doc(id, |_, txn| {
                let map = txn.get_map("props").expect("created above");
                for (k, v) in props {
                    map.insert(txn, k, v);
                }
            });
        }

        fn delete(&mut self, id: &str) {
            self.edit_meta(|pages, txn| {
                pages.remove(txn, id);
            });
            self.hub().delete(id).unwrap();
        }

        fn sync(&mut self) {
            let changed = self.hub().take_changed();
            self.mirror.note_changes(changed, Instant::now());
            let plan = self
                .mirror
                .plan(&self.hub, &self.attachments, &self.ws)
                .unwrap();
            self.mirror.apply(plan, &self.attachments).unwrap();
        }

        fn expected(&self) -> BTreeMap<String, Vec<u8>> {
            let out = tempfile::tempdir().unwrap();
            let bundle = export::workspace(
                self.hub().store(),
                &self.attachments,
                &self.ws,
                "My Notes",
                Format::Markdown,
            )
            .unwrap();
            export::write_bundle(&bundle, &self.attachments, out.path()).unwrap();
            files_in(out.path())
        }

        fn actual(&self) -> BTreeMap<String, Vec<u8>> {
            let mut files = files_in(self.mirror.root());
            files.remove(MANIFEST);
            files
        }

        fn assert_matches_export(&self, context: &str) {
            let expected = self.expected();
            let actual = self.actual();
            assert_eq!(
                actual.keys().collect::<Vec<_>>(),
                expected.keys().collect::<Vec<_>>(),
                "file list differs {context}"
            );
            for (path, bytes) in &expected {
                assert_eq!(
                    String::from_utf8_lossy(&actual[path]),
                    String::from_utf8_lossy(bytes),
                    "{path} differs {context}"
                );
            }
            let dirs = dirs_in(self.mirror.root());
            for dir in dirs {
                assert!(
                    fs::read_dir(&dir).unwrap().next().is_some(),
                    "{} is an empty folder {context}",
                    dir.display()
                );
            }
        }

        fn live(&self) -> Vec<(String, Option<String>, bool)> {
            let meta = self.hub().store().load(&self.ws).unwrap();
            page_entries(&meta)
                .unwrap_or_default()
                .into_iter()
                .map(|e| (e.id, e.parent_id, e.trashed_at.is_some()))
                .collect()
        }
    }

    fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in fs::read_dir(&d).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else {
                    let rel = path
                        .strip_prefix(dir)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.insert(rel, fs::read(&path).unwrap());
                }
            }
        }
        out
    }

    fn dirs_in(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(d) = stack.pop() {
            for entry in fs::read_dir(&d).unwrap().flatten() {
                if entry.path().is_dir() {
                    out.push(entry.path());
                    stack.push(entry.path());
                }
            }
        }
        out
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self, n: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) % n as u64) as usize
        }
    }

    fn is_ancestor(pages: &[(String, Option<String>, bool)], ancestor: &str, of: &str) -> bool {
        let mut current = Some(of.to_owned());
        let mut steps = 0;
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            steps += 1;
            if steps > pages.len() {
                return false;
            }
            current = pages.iter().find(|p| p.0 == id).and_then(|p| p.1.clone());
        }
        false
    }

    #[test]
    fn stays_identical_to_a_full_export_through_heavy_editing() {
        for seed in 1..=6u64 {
            let mut env = Env::new();
            let mut rng = Rng(seed);
            let mut next_id = 0;
            let mut databases: Vec<String> = Vec::new();
            for step in 0..160 {
                let pages = env.live();
                databases.retain(|d| pages.iter().any(|p| p.0 == *d));
                let pick =
                    |rng: &mut Rng| pages.get(rng.next(pages.len().max(1))).map(|p| p.0.clone());
                match rng.next(13) {
                    0 | 1 => {
                        next_id += 1;
                        let id = format!("0199a0c4-0000-7000-8000-{next_id:012}");
                        let parent = match rng.next(4) {
                            0 if !databases.is_empty() => {
                                Some(databases[rng.next(databases.len())].clone())
                            }
                            0 | 1 => pick(&mut rng),
                            _ => None,
                        };
                        let title = TITLES[rng.next(TITLES.len())];
                        if rng.next(4) == 0 {
                            env.create_kind(&id, title, parent.as_deref(), "database");
                            env.set_property(
                                &id,
                                "p1",
                                "Status",
                                "select",
                                &[("o1", "Todo"), ("o2", "Done")],
                            );
                            env.set_property(&id, "p2", "Points", "number", &[]);
                            env.set_property(
                                &id,
                                "p3",
                                "Tags",
                                "multiSelect",
                                &[("t1", "home"), ("t2", "work")],
                            );
                            databases.push(id);
                        } else {
                            env.create(&id, title, parent.as_deref());
                        }
                    }
                    10 | 11 => {
                        if let Some(id) = pick(&mut rng) {
                            let status = ["o1", "o2", "gone"][rng.next(3)];
                            let tags: Vec<Any> = ["t1", "t2"][..rng.next(3)]
                                .iter()
                                .map(|t| Any::from(*t))
                                .collect();
                            env.set_props(
                                &id,
                                vec![
                                    ("p1", Any::from(status)),
                                    ("p2", Any::from(rng.next(100) as f64)),
                                    ("p3", Any::from(tags)),
                                ],
                            );
                        }
                    }
                    12 => {
                        if !databases.is_empty() {
                            let db = databases[rng.next(databases.len())].clone();
                            let name = ["Status", "State", "Stage"][rng.next(3)];
                            let done = ["Done", "Finished"][rng.next(2)];
                            env.set_property(
                                &db,
                                "p1",
                                name,
                                "select",
                                &[("o1", "Todo"), ("o2", done)],
                            );
                        }
                    }
                    2 => {
                        if let Some(id) = pick(&mut rng) {
                            env.set_field(&id, "title", Any::from(TITLES[rng.next(TITLES.len())]));
                        }
                    }
                    3 => {
                        if let (Some(id), target) = (pick(&mut rng), pick(&mut rng)) {
                            let parent = target.filter(|t| !is_ancestor(&pages, &id, t));
                            env.set_field(&id, "parentId", parent.map_or(Any::Null, Any::from));
                        }
                    }
                    4 => {
                        if let Some(id) = pick(&mut rng) {
                            let trashed = pages.iter().any(|p| p.0 == id && p.2);
                            let value = if trashed {
                                Any::Null
                            } else {
                                Any::from(1_790_000_000_000.0)
                            };
                            env.set_field(&id, "trashedAt", value);
                        }
                    }
                    5 => {
                        if let Some(id) = pick(&mut rng) {
                            env.delete(&id);
                        }
                    }
                    6 => {
                        if let Some(id) = pick(&mut rng) {
                            env.set_field(&id, "icon", Any::from(["", "📚", "🌱"][rng.next(3)]));
                        }
                    }
                    _ => {
                        if let Some(id) = pick(&mut rng) {
                            let mut inlines =
                                vec![Inline::text(format!("Step {step} #tag{}", rng.next(3)))];
                            for _ in 0..rng.next(3) {
                                if let Some(target) = pick(&mut rng) {
                                    inlines.push(Inline::text(" see "));
                                    inlines.push(Inline::PageLink(target));
                                }
                            }
                            let mut blocks = vec![Block::Paragraph(inlines)];
                            if rng.next(3) == 0 {
                                blocks.push(Block::Image(env.image.clone(), "pic".into()));
                            }
                            env.set_content(&id, blocks);
                        }
                    }
                }
                if rng.next(3) == 0 {
                    env.sync();
                    env.assert_matches_export(&format!("after step {step} (seed {seed})"));
                }
            }
            env.sync();
            env.assert_matches_export(&format!("at the end (seed {seed})"));

            let root = env.mirror.root().to_path_buf();
            env.mirror = Mirror::open(&root).unwrap();
            env.sync();
            env.assert_matches_export(&format!("after a restart (seed {seed})"));
        }
    }

    #[test]
    fn never_overwrites_or_deletes_files_it_did_not_write() {
        let mut env = Env::new();
        let root = env.mirror.root().to_path_buf();
        env.create("0199a0c4-0000-7000-8000-000000000001", "Kept", None);
        env.sync();
        fs::write(root.join("Mine.md"), "my own note").unwrap();
        env.create("0199a0c4-0000-7000-8000-000000000002", "Mine", None);
        env.sync();
        assert_eq!(
            fs::read_to_string(root.join("Mine.md")).unwrap(),
            "my own note"
        );
        assert_eq!(env.mirror.status().conflicts, ["Mine.md"]);

        env.create("0199a0c4-0000-7000-8000-000000000003", "Other", None);
        env.sync();
        assert_eq!(env.mirror.status().conflicts, ["Mine.md"]);
        fs::remove_file(root.join("Mine.md")).unwrap();
        env.sync();
        assert!(root.join("Mine.md").is_file());
        assert!(env.mirror.status().conflicts.is_empty());

        fs::write(root.join("Kept.md"), "edited by hand").unwrap();
        env.set_field(
            "0199a0c4-0000-7000-8000-000000000001",
            "trashedAt",
            Any::from(1.0),
        );
        env.sync();
        assert_eq!(
            fs::read_to_string(root.join("Kept.md")).unwrap(),
            "edited by hand"
        );
    }

    #[test]
    fn only_empty_or_mirror_folders_can_be_chosen() {
        let dir = tempfile::tempdir().unwrap();
        Mirror::check_folder(dir.path()).unwrap();
        fs::write(dir.path().join("notes.txt"), "x").unwrap();
        assert!(matches!(
            Mirror::check_folder(dir.path()),
            Err(MirrorError::NotEmpty)
        ));
        fs::write(dir.path().join(MANIFEST), "{}").unwrap();
        Mirror::check_folder(dir.path()).unwrap();
    }

    #[test]
    fn waits_for_a_quiet_moment_but_not_forever() {
        let mut env = Env::new();
        env.sync();
        let t0 = Instant::now();
        assert!(!env.mirror.is_due(t0));
        env.mirror.note_changes(["a".to_owned()], t0);
        assert!(!env.mirror.is_due(t0 + Duration::from_millis(500)));
        assert!(env.mirror.is_due(t0 + QUIET));
        for i in 1..10 {
            env.mirror
                .note_changes([format!("b{i}")], t0 + Duration::from_millis(600 * i));
        }
        assert!(!env.mirror.is_due(t0 + Duration::from_millis(4900)));
        assert!(env.mirror.is_due(t0 + MAX_DELAY));
    }

    #[test]
    fn a_failure_is_retried_after_a_pause() {
        let mut env = Env::new();
        let t0 = Instant::now();
        assert!(env.mirror.is_due(t0) && env.mirror.has_work());
        env.mirror.fail(&MirrorError::NotEmpty, t0);
        assert!(!env.mirror.is_due(t0 + Duration::from_secs(1)));
        assert!(env.mirror.is_due(t0 + RETRY));
        env.sync();
        assert!(!env.mirror.is_due(t0 + RETRY) && !env.mirror.has_work());
        assert_eq!(env.mirror.status().error, None);
    }

    #[test]
    fn a_folder_that_comes_back_after_startup_is_still_recognized() {
        let mut env = Env::new();
        env.create("0199a0c4-0000-7000-8000-000000000001", "Kept", None);
        env.sync();
        let root = env.mirror.root().to_path_buf();
        let unplugged = root.with_extension("unplugged");
        fs::rename(&root, &unplugged).unwrap();
        env.mirror = Mirror::open(&root).unwrap();
        assert!(
            env.mirror
                .plan(&env.hub, &env.attachments, &env.ws)
                .is_err()
        );
        fs::rename(&unplugged, &root).unwrap();
        env.sync();
        assert!(env.mirror.status().conflicts.is_empty());
        env.assert_matches_export("after the folder came back");
    }

    #[test]
    fn reports_a_missing_folder() {
        let mut env = Env::new();
        env.sync();
        let root = env.mirror.root().to_path_buf();
        fs::remove_dir_all(&root).unwrap();
        env.create("0199a0c4-0000-7000-8000-000000000001", "Lost", None);
        let changed = env.hub().take_changed();
        env.mirror.note_changes(changed, Instant::now());
        let err = env
            .mirror
            .plan(&env.hub, &env.attachments, &env.ws)
            .err()
            .unwrap();
        assert!(matches!(err, MirrorError::Missing(_)));
        assert!(!root.exists(), "a missing folder is never recreated");
    }
}
