use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use yrs::{Any, Doc, Map, MapPrelim, ReadTxn, StateVector, Transact};

use crate::attachments::AttachmentStore;
use crate::blocks::{self, PageBody};
use crate::export::{FRONTMATTER_KEYS, TEMPLATE_KEY};
use crate::hub::lock;
use crate::markdown::frontmatter;
use crate::markdown::parse::{self, Resolver};
use crate::{DocHub, Result, order_key, time};

const MAX_NOTE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_NOTES: usize = 20_000;
const MAX_SKIPPED: usize = 50;
const DOCS_PER_LOCK: usize = 25;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub pages: usize,
    pub images: usize,
    pub root: Option<String>,
    pub skipped: Vec<String>,
}

struct Note {
    rel: String,
    id: String,
    title: String,
    icon: String,
    template: bool,
    created_at: i64,
    props: BTreeMap<String, Any>,
    body: String,
}

struct NewPage {
    id: String,
    title: String,
    icon: String,
    kind: &'static str,
    parent: Option<String>,
    sort_name: String,
    created_at: i64,
}

pub trait Source {
    fn files(&self, skipped: &mut Vec<String>) -> Vec<String>;
    fn size(&self, file: &str) -> std::result::Result<u64, String>;
    fn read(&self, file: &str) -> std::result::Result<Vec<u8>, String>;
    fn modified(&self, file: &str) -> Option<i64>;
}

struct Folder<'a>(&'a Path);

impl Source for Folder<'_> {
    fn files(&self, skipped: &mut Vec<String>) -> Vec<String> {
        let mut files = Vec::new();
        walk(self.0, "", &mut files, skipped);
        files
    }

    fn size(&self, file: &str) -> std::result::Result<u64, String> {
        fs::metadata(self.0.join(file))
            .map(|meta| meta.len())
            .map_err(|e| e.to_string())
    }

    fn read(&self, file: &str) -> std::result::Result<Vec<u8>, String> {
        fs::read(self.0.join(file)).map_err(|e| e.to_string())
    }

    fn modified(&self, file: &str) -> Option<i64> {
        let at = fs::metadata(self.0.join(file)).ok()?.modified().ok()?;
        let since = at.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(since.as_millis() as i64)
    }
}

#[derive(Default)]
pub struct Uploaded(pub BTreeMap<String, (Vec<u8>, Option<i64>)>);

impl Uploaded {
    pub fn insert(&mut self, path: &str, bytes: Vec<u8>, modified: Option<i64>) {
        if let Some(path) = normalize(path)
            && !path.split('/').any(|part| part.starts_with('.'))
        {
            self.0.insert(path, (bytes, modified));
        }
    }

    fn get(&self, file: &str) -> std::result::Result<&(Vec<u8>, Option<i64>), String> {
        self.0.get(file).ok_or_else(|| "missing".to_owned())
    }
}

impl Source for Uploaded {
    fn files(&self, _skipped: &mut Vec<String>) -> Vec<String> {
        self.0.keys().cloned().collect()
    }

    fn size(&self, file: &str) -> std::result::Result<u64, String> {
        self.get(file).map(|(bytes, _)| bytes.len() as u64)
    }

    fn read(&self, file: &str) -> std::result::Result<Vec<u8>, String> {
        self.get(file).map(|(bytes, _)| bytes.clone())
    }

    fn modified(&self, file: &str) -> Option<i64> {
        self.get(file).ok()?.1
    }
}

pub fn import_folder(
    hub: &Mutex<DocHub>,
    attachments: &AttachmentStore,
    workspace_id: &str,
    dir: &Path,
    wrap_in: Option<&str>,
) -> Result<ImportReport> {
    import_from(hub, attachments, workspace_id, &Folder(dir), wrap_in)
}

pub fn import_from(
    hub: &Mutex<DocHub>,
    attachments: &AttachmentStore,
    workspace_id: &str,
    source: &dyn Source,
    wrap_in: Option<&str>,
) -> Result<ImportReport> {
    let mut report = ImportReport::default();
    let mut unreadable = Vec::new();
    let mut files = source.files(&mut unreadable);
    for message in unreadable {
        skip(&mut report, message);
    }
    files.sort();

    let known = lock(hub).store().load(workspace_id)?;
    let mut used_ids: HashSet<String> = existing_pages(&known).into_keys().collect();

    let mut notes = Vec::new();
    for rel in files.iter().filter(|f| is_note(f)) {
        if notes.len() >= MAX_NOTES {
            skip(
                &mut report,
                format!("{rel}: too many notes, stopped at {MAX_NOTES}"),
            );
            break;
        }
        match read_note(source, rel, hub, &mut used_ids) {
            Ok(note) => notes.push(note),
            Err(reason) => skip(&mut report, format!("{rel}: {reason}")),
        }
    }

    let now = time::now_ms();
    let root_id = wrap_in.map(|_| crate::ids::new_id());
    let note_index: HashMap<String, usize> = notes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.rel.to_lowercase(), i))
        .collect();
    let mut folder_pages: HashMap<String, String> = HashMap::new();
    let mut pages: Vec<NewPage> = Vec::new();

    let mut dirs: Vec<String> = notes
        .iter()
        .flat_map(|n| ancestors(&n.rel))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    dirs.sort_by_key(|d| d.matches('/').count());
    for d in &dirs {
        let parent = folder_parent(&folder_pages, split_dir(d).0, root_id.as_deref());
        let name = d.rsplit('/').next().unwrap_or(d);
        let id = match note_index.get(&format!("{d}.md").to_lowercase()) {
            Some(&i) => notes[i].id.clone(),
            None => {
                let id = crate::ids::new_id();
                pages.push(NewPage {
                    id: id.clone(),
                    title: name.to_owned(),
                    icon: String::new(),
                    kind: "page",
                    parent: parent.clone(),
                    sort_name: name.to_lowercase(),
                    created_at: now,
                });
                id
            }
        };
        folder_pages.insert(d.clone(), id);
    }
    for note in &notes {
        let (dir_part, file) = split_dir(&note.rel);
        pages.push(NewPage {
            id: note.id.clone(),
            title: note.title.clone(),
            icon: note.icon.clone(),
            kind: if note.template { "template" } else { "page" },
            parent: folder_parent(&folder_pages, dir_part, root_id.as_deref()),
            sort_name: strip_ext(file).to_lowercase(),
            created_at: note.created_at,
        });
    }

    let mut resolver = VaultResolver::new(source, &files, &notes, attachments);
    let mut docs: Vec<(&str, Vec<u8>)> = Vec::with_capacity(notes.len());
    for note in &notes {
        resolver.current_dir = split_dir(&note.rel).0.to_owned();
        let blocks = parse::parse(&note.body, &mut resolver);
        let doc = Doc::new();
        blocks::write_page(
            &doc,
            &PageBody {
                blocks,
                props: note.props.clone(),
            },
        );
        let update = doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        docs.push((&note.id, update));
    }
    for batch in docs.chunks(DOCS_PER_LOCK) {
        let mut hub = lock(hub);
        for (id, update) in batch {
            hub.apply_update(id, update, None)?;
        }
    }
    report.images = resolver.imported.len();
    for message in resolver.skipped {
        skip(&mut report, message);
    }

    if let (Some(root), Some(title)) = (&root_id, wrap_in) {
        pages.push(NewPage {
            id: root.clone(),
            title: title.to_owned(),
            icon: String::new(),
            kind: "page",
            parent: None,
            sort_name: String::new(),
            created_at: now,
        });
    }
    report.pages = pages.len();
    report.root = root_id;
    if !pages.is_empty() {
        let mut hub = lock(hub);
        let meta = hub.store().load(workspace_id)?;
        let update = add_pages(&meta, &existing_pages(&meta), pages);
        hub.apply_update(workspace_id, &update, None)?;
    }
    Ok(report)
}

fn skip(report: &mut ImportReport, message: String) {
    if report.skipped.len() < MAX_SKIPPED {
        report.skipped.push(message);
    }
}

fn walk(root: &Path, rel: &str, out: &mut Vec<String>, skipped: &mut Vec<String>) {
    let dir = if rel.is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    };
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) => {
            skipped.push(format!("{}: {e}", if rel.is_empty() { "." } else { rel }));
            return;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let child = if rel.is_empty() {
            name
        } else {
            format!("{rel}/{name}")
        };
        if kind.is_dir() {
            walk(root, &child, out, skipped);
        } else if kind.is_file() {
            out.push(child);
        }
    }
}

fn is_note(rel: &str) -> bool {
    let lower = rel.to_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn strip_ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(at) if at > 0 => &name[..at],
        _ => name,
    }
}

fn split_dir(rel: &str) -> (&str, &str) {
    match rel.rfind('/') {
        Some(at) => (&rel[..at], &rel[at + 1..]),
        None => ("", rel),
    }
}

fn ancestors(rel: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut dir = split_dir(rel).0;
    while !dir.is_empty() {
        out.push(dir.to_owned());
        dir = split_dir(dir).0;
    }
    out
}

fn folder_parent(
    folders: &HashMap<String, String>,
    dir: &str,
    root: Option<&str>,
) -> Option<String> {
    if dir.is_empty() {
        return root.map(str::to_owned);
    }
    folders
        .get(dir)
        .cloned()
        .or_else(|| folder_parent(folders, split_dir(dir).0, root))
}

fn read_note(
    source: &dyn Source,
    rel: &str,
    hub: &Mutex<DocHub>,
    used: &mut HashSet<String>,
) -> std::result::Result<Note, String> {
    if source.size(rel)? > MAX_NOTE_BYTES {
        return Err("larger than 10 MB".into());
    }
    let bytes = source.read(rel)?;
    let text = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    let (yaml, body) = frontmatter::split(&text);
    let mut props: BTreeMap<String, Any> = BTreeMap::new();
    let mut fm_id = None;
    let mut created = None;
    let mut title = None;
    let mut icon = String::new();
    let mut template = false;
    for (key, value) in yaml.map(frontmatter::parse).unwrap_or_default() {
        match (key.as_str(), &value) {
            (TEMPLATE_KEY, Any::Bool(true)) => template = true,
            ("id", Any::String(s)) => fm_id = Some(s.to_string()),
            ("created", Any::String(s)) => created = time::parse_iso(s),
            ("title", Any::String(s)) => title = Some(s.to_string()),
            ("icon", Any::String(s)) => icon = s.to_string(),
            (k, _) if FRONTMATTER_KEYS.contains(&k) => {}
            _ => {
                props.insert(key, value);
            }
        }
    }
    let id = match fm_id {
        Some(id)
            if is_uuid(&id)
                && !used.contains(&id)
                && !lock(hub).store().exists(&id).unwrap_or(true) =>
        {
            id
        }
        _ => crate::ids::new_id(),
    };
    used.insert(id.clone());
    let modified = source.modified(rel);
    let file = split_dir(rel).1;
    Ok(Note {
        rel: rel.to_owned(),
        id,
        title: title.unwrap_or_else(|| strip_ext(file).to_owned()),
        icon,
        template,
        created_at: created.or(modified).unwrap_or_else(time::now_ms),
        props,
        body: body.to_owned(),
    })
}

fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit() && !c.is_ascii_uppercase(),
        })
}

fn existing_pages(meta: &Doc) -> HashMap<String, (Option<String>, String)> {
    crate::extract::page_entries(meta)
        .unwrap_or_default()
        .into_iter()
        .map(|e| (e.id, (e.parent_id, e.order)))
        .collect()
}

fn add_pages(
    meta: &Doc,
    existing: &HashMap<String, (Option<String>, String)>,
    pages: Vec<NewPage>,
) -> Vec<u8> {
    let mut by_parent: BTreeMap<Option<String>, Vec<&NewPage>> = BTreeMap::new();
    for page in &pages {
        by_parent.entry(page.parent.clone()).or_default().push(page);
    }
    let map = meta.get_or_insert_map("pages");
    let before = meta.transact().state_vector();
    {
        let mut txn = meta.transact_mut();
        for (parent, mut siblings) in by_parent {
            siblings.sort_by(|a, b| a.sort_name.cmp(&b.sort_name).then_with(|| a.id.cmp(&b.id)));
            let last = existing
                .values()
                .filter(|(p, _)| *p == parent)
                .map(|(_, order)| order.as_str())
                .filter(|o| order_key::is_valid(o))
                .max();
            let keys = order_key::keys_after(last, siblings.len());
            for (page, order) in siblings.into_iter().zip(keys) {
                let parent: Any = page.parent.as_deref().map_or(Any::Null, Any::from);
                map.insert(
                    &mut txn,
                    page.id.as_str(),
                    MapPrelim::from([
                        ("title".to_owned(), Any::from(page.title.as_str())),
                        ("icon".to_owned(), Any::from(page.icon.as_str())),
                        ("parentId".to_owned(), parent),
                        ("order".to_owned(), Any::from(order)),
                        ("kind".to_owned(), Any::from(page.kind)),
                        ("createdAt".to_owned(), Any::from(page.created_at as f64)),
                        ("trashedAt".to_owned(), Any::Null),
                    ]),
                );
            }
        }
    }
    meta.transact().encode_state_as_update_v1(&before)
}

struct VaultResolver<'a> {
    source: &'a dyn Source,
    current_dir: String,
    notes_by_path: HashMap<String, String>,
    notes_by_stem: HashMap<String, Vec<(String, String)>>,
    aliases: HashMap<String, String>,
    files_by_path: HashMap<String, String>,
    files_by_name: HashMap<String, Vec<String>>,
    attachments: &'a AttachmentStore,
    images: HashMap<String, Option<String>>,
    imported: HashSet<String>,
    skipped: Vec<String>,
}

impl<'a> VaultResolver<'a> {
    fn new(
        source: &'a dyn Source,
        files: &[String],
        notes: &[Note],
        attachments: &'a AttachmentStore,
    ) -> Self {
        let mut resolver = VaultResolver {
            source,
            current_dir: String::new(),
            notes_by_path: HashMap::new(),
            notes_by_stem: HashMap::new(),
            aliases: HashMap::new(),
            files_by_path: HashMap::new(),
            files_by_name: HashMap::new(),
            attachments,
            images: HashMap::new(),
            imported: HashSet::new(),
            skipped: Vec::new(),
        };
        for note in notes {
            let key = strip_ext(&note.rel).to_lowercase();
            let stem = split_dir(&key).1.to_owned();
            resolver.notes_by_path.insert(key.clone(), note.id.clone());
            resolver
                .notes_by_stem
                .entry(stem)
                .or_default()
                .push((key, note.id.clone()));
            if let Some(Any::Array(aliases)) = note.props.get("aliases") {
                for alias in aliases.iter() {
                    if let Any::String(a) = alias {
                        resolver
                            .aliases
                            .entry(a.to_lowercase())
                            .or_insert_with(|| note.id.clone());
                    }
                }
            }
        }
        for file in files.iter().filter(|f| !is_note(f)) {
            resolver
                .files_by_path
                .insert(file.to_lowercase(), file.clone());
            resolver
                .files_by_name
                .entry(split_dir(file).1.to_lowercase())
                .or_default()
                .push(file.clone());
        }
        resolver
    }

    fn candidates(&self, target: &str) -> Vec<String> {
        let target = target.trim().trim_start_matches("./").to_lowercase();
        let mut out = Vec::new();
        if let Some(rel) = normalize(&join(&self.current_dir.to_lowercase(), &target)) {
            out.push(rel);
        }
        if let Some(rel) = normalize(&target) {
            out.push(rel);
        }
        out
    }

    fn pick_closest(&self, mut options: Vec<(String, String)>) -> Option<String> {
        let here = self.current_dir.to_lowercase();
        options.sort_by_key(|(path, _)| {
            let same_dir = split_dir(path).0 == here;
            (!same_dir, path.matches('/').count(), path.clone())
        });
        options.into_iter().next().map(|(_, id)| id)
    }

    fn find_file(&self, target: &str) -> Option<String> {
        for candidate in self.candidates(target) {
            if let Some(file) = self.files_by_path.get(&candidate) {
                return Some(file.clone());
            }
        }
        let name = target.rsplit('/').next().unwrap_or(target).to_lowercase();
        let options: Vec<(String, String)> = self
            .files_by_name
            .get(&name)?
            .iter()
            .map(|f| (f.to_lowercase(), f.clone()))
            .collect();
        self.pick_closest(options)
    }
}

impl Resolver for VaultResolver<'_> {
    fn page(&mut self, target: &str) -> Option<String> {
        let target = target.trim();
        let lower = target.to_lowercase();
        let bare = lower
            .strip_suffix(".md")
            .or_else(|| lower.strip_suffix(".markdown"))
            .unwrap_or(&lower);
        for candidate in self.candidates(bare) {
            if let Some(id) = self.notes_by_path.get(&candidate) {
                return Some(id.clone());
            }
        }
        if bare.contains('/') {
            let suffix = format!("/{}", bare.trim_start_matches('/'));
            let options: Vec<(String, String)> = self
                .notes_by_path
                .iter()
                .filter(|(path, _)| path.ends_with(&suffix))
                .map(|(p, id)| (p.clone(), id.clone()))
                .collect();
            if let Some(id) = self.pick_closest(options) {
                return Some(id);
            }
        }
        let stem = bare.rsplit('/').next().unwrap_or(bare);
        if let Some(options) = self.notes_by_stem.get(stem).cloned()
            && let Some(id) = self.pick_closest(options)
        {
            return Some(id);
        }
        self.aliases.get(&lower).cloned()
    }

    fn image(&mut self, target: &str) -> Option<String> {
        let file = self.find_file(target)?;
        if let Some(cached) = self.images.get(&file) {
            return cached.clone();
        }
        let result = self
            .source
            .read(&file)
            .and_then(|bytes| self.attachments.put(&bytes).map_err(|e| e.to_string()));
        let id = match result {
            Ok(attachment) => {
                self.imported.insert(attachment.id.clone());
                Some(attachment.id)
            }
            Err(reason) => {
                self.skipped.push(format!("{file}: {reason}"));
                None
            }
        };
        self.images.insert(file, id.clone());
        id
    }
}

fn join(dir: &str, target: &str) -> String {
    if dir.is_empty() || target.starts_with('/') {
        target.trim_start_matches('/').to_owned()
    } else {
        format!("{dir}/{target}")
    }
}

fn normalize(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}
