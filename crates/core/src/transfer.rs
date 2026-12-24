use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Mutex;

use yrs::updates::decoder::Decode;
use yrs::{
    Any, Doc, GetString, Map, MapPrelim, Out, ReadTxn, StateVector, Text, Transact, TransactionMut,
    Xml, XmlElementPrelim, XmlElementRef, XmlFragment, XmlOut, XmlTextPrelim, XmlTextRef,
};

use crate::database::{self, Schema};
use crate::extract::{self, PageEntry};
use crate::hub::lock;
use crate::{DocHub, Error, Result, blocks, ids, order_key, time};

const DOCS_PER_LOCK: usize = 25;
const PAGE_SETTINGS: [&str; 2] = ["journalId", "dailyTemplateId"];

#[derive(Debug, Clone, Copy, Default)]
pub struct Request<'a> {
    pub pages: Option<&'a [String]>,
    pub with_inner: bool,
    pub parent: Option<&'a str>,
    pub wrap_in: Option<&'a str>,
}

#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub hub: &'a Mutex<DocHub>,
    pub workspace: &'a str,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Check {
    pub pages: usize,
    pub links_left: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copied {
    pub pages: usize,
    pub links_left: usize,
    pub images: BTreeSet<String>,
    pub roots: Vec<String>,
    sources: Vec<String>,
}

struct Selection {
    pages: Vec<PageEntry>,
    parents: HashMap<String, Option<String>>,
    all: HashMap<String, PageEntry>,
}

impl Selection {
    fn new(entries: Vec<PageEntry>, request: &Request<'_>) -> Self {
        let trashed: HashSet<String> = extract::trashed_ids(&entries)
            .into_iter()
            .map(str::to_owned)
            .collect();
        let mut children: HashMap<Option<&str>, Vec<&PageEntry>> = HashMap::new();
        let known: HashSet<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        for entry in entries.iter().filter(|e| !trashed.contains(&e.id)) {
            let parent = entry.parent_id.as_deref().filter(|p| known.contains(p));
            children.entry(parent).or_default().push(entry);
        }
        for siblings in children.values_mut() {
            siblings.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        }
        let wanted: Option<HashSet<&str>> = request
            .pages
            .map(|ids| ids.iter().map(String::as_str).collect());

        let mut pages = Vec::new();
        let mut parents = HashMap::new();
        let mut stack: Vec<(&PageEntry, Option<&str>, bool)> = Vec::new();
        for root in children.get(&None).into_iter().flatten().rev() {
            stack.push((root, None, false));
        }
        while let Some((entry, above, inherited)) = stack.pop() {
            let chosen = inherited
                || wanted
                    .as_ref()
                    .is_none_or(|ids| ids.contains(entry.id.as_str()));
            if chosen {
                pages.push(entry.clone());
                parents.insert(entry.id.clone(), above.map(str::to_owned));
            }
            let above = if chosen {
                Some(entry.id.as_str())
            } else {
                above
            };
            let inner = chosen && (request.with_inner || entry.kind == "database");
            for child in children
                .get(&Some(entry.id.as_str()))
                .into_iter()
                .flatten()
                .rev()
            {
                stack.push((child, above, inner));
            }
        }
        let all = entries.into_iter().map(|e| (e.id.clone(), e)).collect();
        Self {
            pages,
            parents,
            all,
        }
    }

    fn contains(&self, id: &str) -> bool {
        self.parents.contains_key(id)
    }

    fn left_database<'p>(&self, page: &'p PageEntry) -> Option<&'p str> {
        page.parent_id
            .as_deref()
            .filter(|p| !self.contains(p))
            .filter(|p| self.all.get(*p).is_some_and(|e| e.kind == "database"))
    }
}

fn select(place: Place<'_>, request: &Request<'_>) -> Result<(Selection, Doc)> {
    let meta = lock(place.hub).store().load(place.workspace)?;
    let entries = extract::page_entries(&meta).unwrap_or_default();
    Ok((Selection::new(entries, request), meta))
}

pub fn check(place: Place<'_>, request: &Request<'_>) -> Result<Check> {
    let (selection, _) = select(place, request)?;
    let mut links_left = 0;
    for batch in selection.pages.chunks(DOCS_PER_LOCK) {
        let hub = lock(place.hub);
        for page in batch {
            links_left += hub
                .store()
                .link_targets(&page.id)?
                .iter()
                .filter(|target| !selection.contains(target))
                .count();
        }
    }
    Ok(Check {
        pages: selection.pages.len(),
        links_left,
    })
}

pub fn copy(from: Place<'_>, to: Place<'_>, request: &Request<'_>) -> Result<Copied> {
    let (selection, source_meta) = select(from, request)?;
    if selection.pages.is_empty() {
        return Err(Error::NothingToCopy);
    }
    check_parent(to, request.parent)?;
    let same_workspace = from.workspace == to.workspace;
    let new_ids: HashMap<&str, String> = selection
        .pages
        .iter()
        .map(|p| (p.id.as_str(), ids::new_id()))
        .collect();
    let mut schemas: HashMap<&str, Option<Schema>> = HashMap::new();
    for page in &selection.pages {
        if let Some(database) = selection.left_database(page)
            && !schemas.contains_key(database)
        {
            let doc = lock(from.hub).store().load(database)?;
            schemas.insert(database, database::read_schema(&doc));
        }
    }

    let mut copied = Copied {
        pages: selection.pages.len(),
        ..Copied::default()
    };
    for batch in selection.pages.chunks(DOCS_PER_LOCK) {
        let mut states = Vec::with_capacity(batch.len());
        {
            let hub = lock(from.hub);
            for page in batch {
                if hub.store().exists(&page.id)? {
                    states.push((page, hub.store().encode_state(&page.id)?));
                }
            }
        }
        let mut updates = Vec::with_capacity(states.len());
        for (page, state) in states {
            let schema = selection
                .left_database(page)
                .and_then(|database| schemas.get(database)?.as_ref());
            let mut rewrite = Rewrite {
                new_ids: &new_ids,
                all: &selection.all,
                keep_outside: same_workspace,
                links_left: 0,
            };
            let doc = rewrite.page(&state, schema)?;
            copied.links_left += rewrite.links_left;
            copied.images.append(&mut extract::attachment_ids(&doc));
            let update = doc
                .transact()
                .encode_state_as_update_v1(&StateVector::default());
            updates.push((new_ids[page.id.as_str()].as_str(), update));
        }
        let mut hub = lock(to.hub);
        for (id, update) in updates {
            hub.apply_update(id, &update, None)?;
        }
    }

    let settings = page_settings(&source_meta);
    let mut hub = lock(to.hub);
    let meta = hub.store().load(to.workspace)?;
    let update = add_entries(&meta, &selection, &new_ids, request, &settings, &mut copied);
    hub.apply_update(to.workspace, &update, None)?;
    copied.sources = selection.pages.into_iter().map(|p| p.id).collect();
    Ok(copied)
}

pub fn trash_originals(from: Place<'_>, copied: &Copied) -> Result<()> {
    let mut hub = lock(from.hub);
    let meta = hub.store().load(from.workspace)?;
    let entries = extract::page_entries(&meta).unwrap_or_default();
    let by_id: HashMap<&str, &PageEntry> = entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let moved: HashSet<&str> = copied.sources.iter().map(String::as_str).collect();
    let trashed = extract::trashed_ids(&entries);
    let home = |entry: &PageEntry| {
        let mut parent = entry.parent_id.as_deref();
        while let Some(id) = parent.filter(|id| moved.contains(id)) {
            parent = by_id.get(id).and_then(|p| p.parent_id.as_deref());
        }
        parent.map(str::to_owned)
    };

    let before = meta.transact().state_vector();
    let pages = meta.get_or_insert_map("pages");
    let now = time::now_ms() as f64;
    let mut last: HashMap<Option<String>, String> = HashMap::new();
    {
        let mut txn = meta.transact_mut();
        for entry in &entries {
            let Some(Out::YMap(map)) = pages.get(&txn, &entry.id) else {
                continue;
            };
            let parent_moved = entry
                .parent_id
                .as_deref()
                .is_some_and(|p| moved.contains(p));
            if moved.contains(entry.id.as_str()) {
                if !parent_moved {
                    map.insert(&mut txn, "trashedAt", now);
                }
            } else if parent_moved && !trashed.contains(entry.id.as_str()) {
                let parent = home(entry);
                let previous = last
                    .get(&parent)
                    .cloned()
                    .or_else(|| last_order(&entries, parent.as_deref()));
                let order = order_key::key_after(previous.as_deref());
                map.insert(&mut txn, "order", order.as_str());
                map.insert(
                    &mut txn,
                    "parentId",
                    parent.as_deref().map_or(Any::Null, Any::from),
                );
                last.insert(parent, order);
            }
        }
    }
    let update = meta.transact().encode_state_as_update_v1(&before);
    hub.apply_update(from.workspace, &update, None)
}

fn check_parent(to: Place<'_>, parent: Option<&str>) -> Result<()> {
    let Some(parent) = parent else {
        return Ok(());
    };
    let meta = lock(to.hub).store().load(to.workspace)?;
    let entries = extract::page_entries(&meta).unwrap_or_default();
    let fits = entries
        .iter()
        .any(|e| e.id == parent && e.kind != "database")
        && !extract::trashed_ids(&entries).contains(parent);
    if fits {
        Ok(())
    } else {
        Err(Error::NoSuchPlace)
    }
}

fn last_order(entries: &[PageEntry], parent: Option<&str>) -> Option<String> {
    entries
        .iter()
        .filter(|e| e.parent_id.as_deref() == parent && order_key::is_valid(&e.order))
        .map(|e| e.order.clone())
        .max()
}

fn page_settings(meta: &Doc) -> Vec<(&'static str, String)> {
    let txn = meta.transact();
    let Some(settings) = txn.get_map("settings") else {
        return Vec::new();
    };
    PAGE_SETTINGS
        .into_iter()
        .filter_map(|key| match settings.get(&txn, key) {
            Some(Out::Any(Any::String(id))) => Some((key, id.to_string())),
            _ => None,
        })
        .collect()
}

fn add_entries(
    meta: &Doc,
    selection: &Selection,
    new_ids: &HashMap<&str, String>,
    request: &Request<'_>,
    settings: &[(&'static str, String)],
    copied: &mut Copied,
) -> Vec<u8> {
    let existing = extract::page_entries(meta).unwrap_or_default();
    let before = meta.transact().state_vector();
    let map = meta.get_or_insert_map("pages");
    let settings_map = meta.get_or_insert_map("settings");
    let mut last: HashMap<Option<String>, String> = HashMap::new();
    let mut place = |parent: Option<String>| {
        let previous = last
            .get(&parent)
            .cloned()
            .or_else(|| last_order(&existing, parent.as_deref()));
        let order = order_key::key_after(previous.as_deref());
        last.insert(parent, order.clone());
        order
    };
    {
        let mut txn = meta.transact_mut();
        let mut top = request.parent.map(str::to_owned);
        if let Some(title) = request.wrap_in {
            let id = ids::new_id();
            let entry = PageEntry {
                id: id.clone(),
                title: title.to_owned(),
                icon: String::new(),
                parent_id: None,
                order: place(top.clone()),
                kind: "page".into(),
                created_at: time::now_ms(),
                trashed_at: None,
            };
            insert_entry(&mut txn, &map, &id, top.as_deref(), &entry.order, &entry);
            copied.roots.push(id.clone());
            top = Some(id);
        }
        for page in &selection.pages {
            let id = &new_ids[page.id.as_str()];
            let parent = match &selection.parents[&page.id] {
                Some(parent) => Some(new_ids[parent.as_str()].clone()),
                None => {
                    if request.wrap_in.is_none() {
                        copied.roots.push(id.clone());
                    }
                    top.clone()
                }
            };
            let order = place(parent.clone());
            insert_entry(&mut txn, &map, id, parent.as_deref(), &order, page);
        }
        if request.pages.is_none() && existing.is_empty() {
            for (key, page) in settings {
                if let Some(id) = new_ids.get(page.as_str()) {
                    settings_map.insert(&mut txn, *key, id.as_str());
                }
            }
        }
    }
    meta.transact().encode_state_as_update_v1(&before)
}

fn insert_entry(
    txn: &mut TransactionMut,
    map: &yrs::MapRef,
    id: &str,
    parent: Option<&str>,
    order: &str,
    page: &PageEntry,
) {
    map.insert(
        txn,
        id,
        MapPrelim::from([
            ("title".to_owned(), Any::from(page.title.as_str())),
            ("icon".to_owned(), Any::from(page.icon.as_str())),
            ("parentId".to_owned(), parent.map_or(Any::Null, Any::from)),
            ("order".to_owned(), Any::from(order)),
            ("kind".to_owned(), Any::from(page.kind.as_str())),
            ("createdAt".to_owned(), Any::from(page.created_at as f64)),
            ("trashedAt".to_owned(), Any::Null),
        ]),
    );
}

struct Rewrite<'a> {
    new_ids: &'a HashMap<&'a str, String>,
    all: &'a HashMap<String, PageEntry>,
    keep_outside: bool,
    links_left: usize,
}

enum Target {
    Here,
    Copy(String),
    Gone(String),
}

impl Rewrite<'_> {
    fn page(&mut self, state: &[u8], left_schema: Option<&Schema>) -> Result<Doc> {
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(
                yrs::Update::decode_v1(state).map_err(|e| Error::InvalidUpdate(e.to_string()))?,
            )
            .map_err(|e| Error::InvalidUpdate(e.to_string()))?;
        if let Some(schema) = left_schema {
            let props = schema.frontmatter(&blocks::read_page(&doc).props);
            let map = doc.get_or_insert_map("props");
            let mut txn = doc.transact_mut();
            map.clear(&mut txn);
            for (name, value) in props {
                map.insert(&mut txn, name, value);
            }
        }
        let mut txn = doc.transact_mut();
        if let Some(root) = txn.get_xml_fragment("content") {
            self.children(&mut txn, &root);
        }
        drop(txn);
        Ok(doc)
    }

    fn target(&self, id: &str) -> Target {
        if let Some(copy) = self.new_ids.get(id) {
            return Target::Copy(copy.clone());
        }
        if self.keep_outside {
            return Target::Here;
        }
        Target::Gone(match self.all.get(id) {
            Some(page) if page.title.trim().is_empty() => "Untitled".into(),
            Some(page) => page.title.clone(),
            None => "Deleted page".into(),
        })
    }

    fn children<F: XmlFragment>(&mut self, txn: &mut TransactionMut, parent: &F) {
        let mut at = 0;
        while let Some(child) = parent.get(txn, at) {
            if let XmlOut::Element(el) = child {
                let attribute = match el.tag().as_ref() {
                    "pageLink" => Some("pageId"),
                    "databaseView" => Some("databaseId"),
                    _ => None,
                };
                let Some(attribute) = attribute else {
                    self.children(txn, &el);
                    at += 1;
                    continue;
                };
                let id = match el.get_attribute(txn, attribute) {
                    Some(Out::Any(Any::String(id))) => id.to_string(),
                    _ => String::new(),
                };
                match self.target(&id) {
                    Target::Here => {}
                    Target::Copy(copy) => {
                        el.insert_attribute(txn, attribute, copy);
                    }
                    Target::Gone(title) if attribute == "pageId" => {
                        self.links_left += 1;
                        at = link_to_text(txn, parent, at, &title);
                        continue;
                    }
                    Target::Gone(title) => {
                        self.links_left += 1;
                        let line: XmlElementRef =
                            parent.insert(txn, at, XmlElementPrelim::empty("paragraph"));
                        line.push_back(txn, XmlTextPrelim::new(title));
                        parent.remove_range(txn, at + 1, 1);
                    }
                }
            }
            at += 1;
        }
    }
}

fn link_to_text<F: XmlFragment>(txn: &mut TransactionMut, parent: &F, at: u32, title: &str) -> u32 {
    let before = at.checked_sub(1).and_then(|i| parent.get(txn, i));
    let (text, next): (XmlTextRef, u32) = match before {
        Some(XmlOut::Text(text)) => {
            parent.remove_range(txn, at, 1);
            (text, at)
        }
        _ => {
            parent.remove_range(txn, at, 1);
            (parent.insert(txn, at, XmlTextPrelim::new("")), at + 1)
        }
    };
    append(txn, &text, title, yrs::types::Attrs::new());
    if let Some(XmlOut::Text(after)) = parent.get(txn, next) {
        for chunk in after.diff(txn, yrs::types::text::YChange::identity) {
            if let Out::Any(Any::String(s)) = chunk.insert {
                let attrs = chunk.attributes.map(|a| *a).unwrap_or_default();
                append(txn, &text, &s, attrs);
            }
        }
        parent.remove_range(txn, next, 1);
    }
    debug_assert!(!text.get_string(txn).is_empty());
    next
}

fn append(txn: &mut TransactionMut, text: &XmlTextRef, s: &str, attrs: yrs::types::Attrs) {
    if !s.is_empty() {
        let end = text.len(txn);
        text.insert_with_attributes(txn, end, s, attrs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DocStore;
    use crate::blocks::{Block, Inline, Marks, PageBody, TaskItem};
    use std::collections::BTreeMap;

    const HOME: &str = "home";
    const AWAY: &str = "away";

    struct Page {
        id: &'static str,
        parent: Option<&'static str>,
        order: &'static str,
        kind: &'static str,
        trashed: bool,
    }

    fn page(id: &'static str, parent: Option<&'static str>, order: &'static str) -> Page {
        Page {
            id,
            parent,
            order,
            kind: "page",
            trashed: false,
        }
    }

    fn workspace(id: &str, pages: &[Page]) -> Mutex<DocHub> {
        let mut hub = DocHub::new(DocStore::open_in_memory().unwrap());
        let meta = Doc::new();
        let map = meta.get_or_insert_map("pages");
        {
            let mut txn = meta.transact_mut();
            for p in pages {
                let entry = PageEntry {
                    id: p.id.into(),
                    title: format!("Title {}", p.id),
                    icon: "🌱".into(),
                    parent_id: None,
                    order: p.order.into(),
                    kind: p.kind.into(),
                    created_at: 1_700_000_000_000,
                    trashed_at: None,
                };
                insert_entry(&mut txn, &map, p.id, p.parent, p.order, &entry);
                if p.trashed
                    && let Some(Out::YMap(entry)) = map.get(&txn, p.id)
                {
                    entry.insert(&mut txn, "trashedAt", 5.0);
                }
            }
        }
        hub.apply_update(id, &state(&meta), None).unwrap();
        Mutex::new(hub)
    }

    fn state(doc: &Doc) -> Vec<u8> {
        doc.transact()
            .encode_state_as_update_v1(&StateVector::default())
    }

    fn write(hub: &Mutex<DocHub>, id: &str, blocks: Vec<Block>) {
        let doc = Doc::new();
        crate::blocks::write_page(
            &doc,
            &PageBody {
                blocks,
                props: BTreeMap::new(),
            },
        );
        lock(hub).apply_update(id, &state(&doc), None).unwrap();
    }

    fn blocks_of(hub: &Mutex<DocHub>, id: &str) -> Vec<Block> {
        let doc = lock(hub).store().load(id).unwrap();
        blocks::read_page(&doc).blocks
    }

    fn entries(hub: &Mutex<DocHub>, workspace: &str) -> Vec<PageEntry> {
        extract::page_entries(&lock(hub).store().load(workspace).unwrap()).unwrap_or_default()
    }

    fn by_title(list: &[PageEntry], id: &str) -> PageEntry {
        let title = format!("Title {id}");
        list.iter()
            .find(|e| e.title == title)
            .unwrap_or_else(|| panic!("{title} is missing"))
            .clone()
    }

    fn place<'a>(hub: &'a Mutex<DocHub>, workspace: &'a str) -> Place<'a> {
        Place { hub, workspace }
    }

    fn bold(s: &str) -> Inline {
        Inline::Text(
            s.into(),
            Marks {
                bold: true,
                ..Marks::default()
            },
        )
    }

    #[test]
    fn a_page_goes_with_everything_inside_it_and_its_links_follow() {
        let home = workspace(
            HOME,
            &[
                page("a", None, "a0"),
                page("b", Some("a"), "a0"),
                page("c", Some("a"), "a1"),
                Page {
                    trashed: true,
                    ..page("old", Some("a"), "a2")
                },
                page("other", None, "a1"),
            ],
        );
        write(
            &home,
            "a",
            vec![
                Block::Paragraph(vec![
                    bold("See "),
                    Inline::PageLink("b".into()),
                    bold(" and "),
                    Inline::PageLink("other".into()),
                    bold(" soon"),
                ]),
                Block::Paragraph(vec![Inline::PageLink("other".into())]),
                Block::TaskList(vec![TaskItem {
                    checked: true,
                    content: vec![Block::Paragraph(vec![
                        Inline::text("Done "),
                        Inline::DueDate("2026-12-24".into()),
                    ])],
                }]),
                Block::Image("f".repeat(64), "A photo".into()),
                Block::DatabaseView("other".into(), None),
            ],
        );
        lock(&home).index_pending();
        let away = workspace(AWAY, &[page("there", None, "a5")]);
        let ids = ["a".to_owned()];
        let request = Request {
            pages: Some(&ids),
            with_inner: true,
            ..Request::default()
        };
        assert_eq!(
            check(place(&home, HOME), &request).unwrap(),
            Check {
                pages: 3,
                links_left: 2
            }
        );

        let copied = copy(place(&home, HOME), place(&away, AWAY), &request).unwrap();
        assert_eq!((copied.pages, copied.links_left), (3, 3));
        assert_eq!(copied.images.len(), 1);
        let list = entries(&away, AWAY);
        assert_eq!(list.len(), 4, "the trashed page stays behind");
        let (a, b, c) = (
            by_title(&list, "a"),
            by_title(&list, "b"),
            by_title(&list, "c"),
        );
        assert_eq!(copied.roots, std::slice::from_ref(&a.id));
        assert!(a.id != "a" && a.parent_id.is_none() && a.order.as_str() > "a5");
        assert_eq!(a.icon, "🌱");
        assert_eq!(a.created_at, 1_700_000_000_000);
        assert_eq!(b.parent_id.as_deref(), Some(a.id.as_str()));
        assert!(b.order < c.order);
        assert_eq!(
            blocks_of(&away, &a.id),
            vec![
                Block::Paragraph(vec![
                    bold("See "),
                    Inline::PageLink(b.id),
                    bold(" and "),
                    Inline::text("Title other"),
                    bold(" soon"),
                ]),
                Block::Paragraph(vec![Inline::text("Title other")]),
                Block::TaskList(vec![TaskItem {
                    checked: true,
                    content: vec![Block::Paragraph(vec![
                        Inline::text("Done "),
                        Inline::DueDate("2026-12-24".into()),
                    ])],
                }]),
                Block::Image("f".repeat(64), "A photo".into()),
                Block::Paragraph(vec![Inline::text("Title other")]),
            ]
        );
        assert_eq!(
            entries(&home, HOME).len(),
            5,
            "copying changes nothing here"
        );
    }

    #[test]
    fn copies_in_the_same_workspace_keep_links_to_other_pages() {
        let home = workspace(HOME, &[page("a", None, "a0"), page("other", None, "a1")]);
        let line = vec![Block::Paragraph(vec![
            Inline::PageLink("other".into()),
            Inline::PageLink("a".into()),
        ])];
        write(&home, "a", line);
        let ids = ["a".to_owned()];
        let request = Request {
            pages: Some(&ids),
            parent: Some("other"),
            ..Request::default()
        };
        let copied = copy(place(&home, HOME), place(&home, HOME), &request).unwrap();
        let copy = &copied.roots[0];
        assert_eq!(copied.links_left, 0);
        assert_eq!(
            blocks_of(&home, copy),
            vec![Block::Paragraph(vec![
                Inline::PageLink("other".into()),
                Inline::PageLink(copy.clone()),
            ])]
        );
        let list = entries(&home, HOME);
        let made = list.iter().find(|e| &e.id == copy).unwrap();
        assert_eq!(made.parent_id.as_deref(), Some("other"));
    }

    #[test]
    fn a_page_the_real_editor_wrote_is_copied_exactly() {
        let home = workspace(HOME, &[page("a", None, "a0")]);
        lock(&home)
            .apply_update("a", include_bytes!("../fixtures/page.ydoc"), None)
            .unwrap();
        let targets: Vec<String> = extract::page_content(&lock(&home).store().load("a").unwrap())
            .unwrap()
            .links
            .into_iter()
            .map(|l| l.target)
            .collect();
        assert!(!targets.is_empty());
        let request = Request::default();
        let copied = copy(place(&home, HOME), place(&home, HOME), &request).unwrap();
        assert_eq!(blocks_of(&home, &copied.roots[0]), blocks_of(&home, "a"));
    }

    #[test]
    fn a_whole_workspace_can_be_wrapped_in_a_page_or_become_the_new_one() {
        let home = workspace(HOME, &[page("a", None, "a0"), page("b", None, "a1")]);
        let meta = lock(&home).store().load(HOME).unwrap();
        meta.get_or_insert_map("settings")
            .insert(&mut meta.transact_mut(), "journalId", "b");
        lock(&home).apply_update(HOME, &state(&meta), None).unwrap();

        let empty = workspace(AWAY, &[]);
        copy(place(&home, HOME), place(&empty, AWAY), &Request::default()).unwrap();
        let list = entries(&empty, AWAY);
        let settings = page_settings(&lock(&empty).store().load(AWAY).unwrap());
        assert_eq!(settings, [("journalId", by_title(&list, "b").id)]);

        let busy = workspace(AWAY, &[page("there", None, "a0")]);
        let request = Request {
            wrap_in: Some("My Notes"),
            ..Request::default()
        };
        let copied = copy(place(&home, HOME), place(&busy, AWAY), &request).unwrap();
        let list = entries(&busy, AWAY);
        assert_eq!(list.len(), 4);
        let wrapper = list.iter().find(|e| e.title == "My Notes").unwrap();
        assert_eq!(copied.roots, std::slice::from_ref(&wrapper.id));
        assert_eq!(by_title(&list, "a").parent_id.as_ref(), Some(&wrapper.id));
        assert!(page_settings(&lock(&busy).store().load(AWAY).unwrap()).is_empty());
    }

    #[test]
    fn moving_trashes_the_originals_and_keeps_pages_that_stay() {
        let home = workspace(
            HOME,
            &[
                page("top", None, "a0"),
                page("a", Some("top"), "a0"),
                page("stays", Some("a"), "a0"),
                page("goes", Some("stays"), "a0"),
                page("inner", Some("a"), "a1"),
            ],
        );
        let away = workspace(AWAY, &[]);
        let ids = ["a".to_owned(), "goes".to_owned(), "inner".to_owned()];
        let request = Request {
            pages: Some(&ids),
            ..Request::default()
        };
        let copied = copy(place(&home, HOME), place(&away, AWAY), &request).unwrap();
        let there = entries(&away, AWAY);
        let a = by_title(&there, "a").id;
        assert_eq!(by_title(&there, "goes").parent_id.as_deref(), Some(&*a));
        trash_originals(place(&home, HOME), &copied).unwrap();
        let list = entries(&home, HOME);
        let trashed = extract::trashed_ids(&list);
        assert_eq!(trashed, HashSet::from(["a", "goes", "inner"]));
        assert_eq!(
            by_title(&list, "stays").parent_id.as_deref(),
            Some("top"),
            "a page that wasn't chosen moves up instead of vanishing"
        );
    }

    #[test]
    fn databases_take_their_rows_and_a_row_alone_keeps_readable_values() {
        let home = workspace(
            HOME,
            &[
                Page {
                    kind: "database",
                    ..page("db", None, "a0")
                },
                page("row", Some("db"), "a0"),
            ],
        );
        let schema = Doc::new();
        {
            let map = schema.get_or_insert_map("schema");
            let mut txn = schema.transact_mut();
            map.insert(
                &mut txn,
                "p1",
                MapPrelim::from([
                    ("name".to_owned(), Any::from("Price")),
                    ("type".to_owned(), Any::from("number")),
                    ("order".to_owned(), Any::from("a0")),
                ]),
            );
        }
        lock(&home)
            .apply_update("db", &state(&schema), None)
            .unwrap();
        let row = Doc::new();
        row.get_or_insert_map("props")
            .insert(&mut row.transact_mut(), "p1", 12.0);
        lock(&home).apply_update("row", &state(&row), None).unwrap();

        let props = |hub: &Mutex<DocHub>, id: &str| {
            blocks::read_page(&lock(hub).store().load(id).unwrap())
                .props
                .into_keys()
                .collect::<Vec<_>>()
        };
        let ids = ["db".to_owned()];
        let away = workspace(AWAY, &[]);
        let request = Request {
            pages: Some(&ids),
            ..Request::default()
        };
        copy(place(&home, HOME), place(&away, AWAY), &request).unwrap();
        let list = entries(&away, AWAY);
        let copied_row = by_title(&list, "row");
        assert_eq!(copied_row.parent_id, Some(by_title(&list, "db").id));
        assert_eq!(props(&away, &copied_row.id), ["p1"]);

        let ids = ["row".to_owned()];
        let alone = workspace(AWAY, &[]);
        let request = Request {
            pages: Some(&ids),
            ..Request::default()
        };
        let copied = copy(place(&home, HOME), place(&alone, AWAY), &request).unwrap();
        assert_eq!(props(&alone, &copied.roots[0]), ["Price"]);

        let request = Request {
            pages: Some(&ids),
            parent: Some("gone"),
            ..Request::default()
        };
        assert!(matches!(
            copy(place(&home, HOME), place(&alone, AWAY), &request),
            Err(Error::NoSuchPlace)
        ));
    }
}
