use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use yrs::types::text::YChange;
use yrs::{
    Any, Doc, Map, MapRef, Out, ReadTxn, Text, Transact, Xml, XmlElementRef, XmlFragment, XmlOut,
    XmlTextRef,
};

pub const LINK_OPEN: char = '\u{E000}';
pub const LINK_CLOSE: char = '\u{E001}';

const TAG_PREFIXES: &[char] = &['(', '[', '{', '"', '\''];

#[derive(Debug, Clone, PartialEq)]
pub struct PageEntry {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub parent_id: Option<String>,
    pub order: String,
    pub kind: String,
    pub created_at: i64,
    pub trashed_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageContent {
    pub body: String,
    pub links: Vec<LinkRef>,
    pub tags: Vec<String>,
    pub tasks: Vec<TaskRef>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRef {
    pub target: String,
    pub context: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRef {
    pub text: String,
    pub checked: bool,
    pub due: Option<String>,
}

pub fn page_entries(doc: &Doc) -> Option<Vec<PageEntry>> {
    let txn = doc.transact();
    let pages = txn.get_map("pages")?;
    let mut entries = Vec::new();
    for (id, value) in pages.iter(&txn) {
        let Out::YMap(entry) = value else {
            continue;
        };
        entries.push(PageEntry {
            id: id.to_owned(),
            title: map_string(&txn, &entry, "title").unwrap_or_default(),
            icon: map_string(&txn, &entry, "icon").unwrap_or_default(),
            parent_id: map_string(&txn, &entry, "parentId"),
            order: map_string(&txn, &entry, "order").unwrap_or_default(),
            kind: map_string(&txn, &entry, "kind").unwrap_or_else(|| "page".into()),
            created_at: map_number(&txn, &entry, "createdAt").unwrap_or(0),
            trashed_at: map_number(&txn, &entry, "trashedAt"),
        });
    }
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    break_cycles(&mut entries);
    Some(entries)
}

pub fn page_ids(doc: &Doc) -> HashSet<String> {
    let txn = doc.transact();
    let Some(pages) = txn.get_map("pages") else {
        return HashSet::new();
    };
    pages
        .iter(&txn)
        .filter(|(_, value)| matches!(value, Out::YMap(_)))
        .map(|(id, _)| id.to_owned())
        .collect()
}

pub fn break_cycles(entries: &mut [PageEntry]) {
    let index: HashMap<String, usize> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (e.id.clone(), i))
        .collect();
    let mut done = vec![false; entries.len()];
    for start in 0..entries.len() {
        let mut path: Vec<usize> = Vec::new();
        let mut on_path: HashMap<usize, usize> = HashMap::new();
        let mut current = Some(start);
        while let Some(i) = current {
            if done[i] {
                break;
            }
            if let Some(&at) = on_path.get(&i) {
                let cut = path[at..]
                    .iter()
                    .copied()
                    .min_by(|&a, &b| entries[a].id.cmp(&entries[b].id))
                    .expect("a cycle has at least one page");
                entries[cut].parent_id = None;
                break;
            }
            on_path.insert(i, path.len());
            path.push(i);
            current = entries[i]
                .parent_id
                .as_deref()
                .and_then(|parent| index.get(parent).copied());
        }
        for i in path {
            done[i] = true;
        }
    }
}

pub fn attachment_ids(doc: &Doc) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    crate::blocks::visit_blocks(&crate::blocks::read_page(doc).blocks, &mut |block| {
        if let crate::blocks::Block::Image(id, _) = block {
            ids.insert(id.clone());
        }
    });
    ids
}

pub fn trashed_ids(entries: &[PageEntry]) -> HashSet<&str> {
    let by_id: HashMap<&str, &PageEntry> = entries.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut known: HashMap<&str, bool> = HashMap::with_capacity(entries.len());
    let mut path: Vec<&str> = Vec::new();
    for entry in entries {
        let mut current = Some(entry);
        let mut trashed = false;
        while let Some(page) = current {
            if let Some(&answer) = known.get(page.id.as_str()) {
                trashed = answer;
                break;
            }
            path.push(&page.id);
            if page.trashed_at.is_some() {
                trashed = true;
                break;
            }
            known.insert(&page.id, false);
            current = page
                .parent_id
                .as_deref()
                .and_then(|parent| by_id.get(parent).copied());
        }
        for id in path.drain(..) {
            known.insert(id, trashed);
        }
    }
    known.retain(|_, trashed| *trashed);
    known.into_keys().collect()
}

pub fn page_content(doc: &Doc) -> Option<PageContent> {
    let txn = doc.transact();
    let root = txn.get_xml_fragment("content")?;
    let mut walker = Walker::default();
    for child in root.children(&txn) {
        walker.node(&txn, child, false);
    }
    Some(walker.finish())
}

pub fn page_props(doc: &Doc) -> Option<BTreeMap<String, serde_json::Value>> {
    let txn = doc.transact();
    let props = txn.get_map("props")?;
    Some(
        props
            .iter(&txn)
            .filter_map(|(key, value)| match value {
                Out::Any(any) => Some((key.to_owned(), any_to_json(&any))),
                _ => None,
            })
            .collect(),
    )
}

pub fn any_to_json(any: &Any) -> serde_json::Value {
    use serde_json::Value;
    match any {
        Any::Null | Any::Undefined | Any::Buffer(_) => Value::Null,
        Any::Bool(b) => Value::Bool(*b),
        Any::Number(n) => n
            .as_f64()
            .and_then(serde_json::Number::from_f64)
            .map_or(Value::Null, Value::Number),
        Any::String(s) => Value::String(s.to_string()),
        Any::Array(items) => Value::Array(items.iter().map(any_to_json).collect()),
        Any::Map(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), any_to_json(v)))
                .collect(),
        ),
    }
}

pub fn scan_tags(text: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (start, c) = chars[i];
        let starts_tag = c == '#'
            && (i == 0 || {
                let prev = chars[i - 1].1;
                prev.is_whitespace() || TAG_PREFIXES.contains(&prev)
            });
        if !starts_tag {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && is_tag_char(chars[j].1) {
            j += 1;
        }
        let end = chars.get(j).map_or(text.len(), |&(at, _)| at);
        let name = &text[start + 1..end];
        if name.chars().any(char::is_alphabetic) {
            found.push((start, end, name.to_lowercase()));
        }
        i = j.max(i + 1);
    }
    found
}

pub fn is_tag_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '/')
}

pub fn strip_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_link = false;
    for c in text.chars() {
        match c {
            LINK_OPEN => in_link = true,
            LINK_CLOSE => in_link = false,
            _ if !in_link => out.push(c),
            _ => {}
        }
    }
    out
}

#[derive(Default)]
struct Walker {
    lines: Vec<String>,
    links: Vec<LinkRef>,
    tags: BTreeSet<String>,
    tasks: Vec<TaskRef>,
}

impl Walker {
    fn node<T: ReadTxn>(&mut self, txn: &T, node: XmlOut, code: bool) {
        match node {
            XmlOut::Element(el) => self.element(txn, &el, code),
            XmlOut::Fragment(fragment) => {
                for child in fragment.children(txn) {
                    self.node(txn, child, code);
                }
            }
            XmlOut::Text(text) => {
                let mut line = Line::default();
                line.text(txn, &text, code);
                self.push_line(line);
            }
        }
    }

    fn element<T: ReadTxn>(&mut self, txn: &T, el: &XmlElementRef, code: bool) {
        let code = code || el.tag().as_ref() == "codeBlock";
        if el.tag().as_ref() == "taskItem" {
            let checked = matches!(
                el.get_attribute(txn, "checked"),
                Some(Out::Any(Any::Bool(true)))
            ) || matches!(el.get_attribute(txn, "checked"), Some(Out::Any(Any::String(s))) if s.as_ref() == "true");
            let first = match el.children(txn).next() {
                Some(XmlOut::Element(first)) => inline_line(txn, &first, code),
                _ => Line::default(),
            };
            self.tasks.push(TaskRef {
                text: collapse_spaces(&first.text),
                checked,
                due: first.due,
            });
        }
        let mut line = Line::default();
        for child in el.children(txn) {
            match child {
                XmlOut::Text(text) => line.text(txn, &text, code),
                XmlOut::Element(inner) if is_inline(&inner) => line.inline(txn, &inner),
                other => {
                    self.push_line(std::mem::take(&mut line));
                    self.node(txn, other, code);
                }
            }
        }
        self.push_line(line);
    }

    fn push_line(&mut self, line: Line) {
        if line.targets.is_empty() && line.text.trim().is_empty() {
            return;
        }
        for (_, _, name) in scan_tags(&line.scan) {
            self.tags.insert(name);
        }
        let context = line.text.trim().to_owned();
        for target in line.targets {
            self.links.push(LinkRef {
                target,
                context: context.clone(),
            });
        }
        let plain = strip_links(&context).trim().to_owned();
        if !plain.is_empty() {
            self.lines.push(plain);
        }
    }

    fn finish(self) -> PageContent {
        PageContent {
            body: self.lines.join("\n"),
            links: self.links,
            tags: self.tags.into_iter().collect(),
            tasks: self.tasks,
        }
    }
}

#[derive(Default)]
struct Line {
    text: String,
    scan: String,
    targets: Vec<String>,
    due: Option<String>,
}

impl Line {
    fn text<T: ReadTxn>(&mut self, txn: &T, text: &XmlTextRef, code: bool) {
        for chunk in text.diff(txn, YChange::identity) {
            let Out::Any(Any::String(s)) = chunk.insert else {
                continue;
            };
            let in_code = code
                || chunk
                    .attributes
                    .as_ref()
                    .is_some_and(|attrs| attrs.contains_key("code"));
            self.text.push_str(&s);
            if in_code {
                self.scan.extend(s.chars().map(|_| ' '));
            } else {
                self.scan.push_str(&s);
            }
        }
    }

    fn inline<T: ReadTxn>(&mut self, txn: &T, el: &XmlElementRef) {
        match el.tag().as_ref() {
            "pageLink" => {
                if let Some(Out::Any(Any::String(id))) = el.get_attribute(txn, "pageId") {
                    self.text.push(LINK_OPEN);
                    self.text.push_str(&id);
                    self.text.push(LINK_CLOSE);
                    self.targets.push(id.to_string());
                }
            }
            "dueDate" => {
                if let Some(Out::Any(Any::String(date))) = el.get_attribute(txn, "date") {
                    self.due.get_or_insert_with(|| date.to_string());
                }
            }
            "hardBreak" => self.text.push(' '),
            _ => {}
        }
        self.scan.push(' ');
    }
}

fn inline_line<T: ReadTxn>(txn: &T, el: &XmlElementRef, code: bool) -> Line {
    let mut line = Line::default();
    for child in el.children(txn) {
        match child {
            XmlOut::Text(text) => line.text(txn, &text, code),
            XmlOut::Element(inner) if is_inline(&inner) => line.inline(txn, &inner),
            _ => {}
        }
    }
    line
}

fn is_inline(el: &XmlElementRef) -> bool {
    matches!(el.tag().as_ref(), "pageLink" | "dueDate" | "hardBreak")
}

fn collapse_spaces(text: &str) -> String {
    text.split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn map_string<T: ReadTxn>(txn: &T, map: &MapRef, key: &str) -> Option<String> {
    match map.get(txn, key) {
        Some(Out::Any(Any::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

fn map_number<T: ReadTxn>(txn: &T, map: &MapRef, key: &str) -> Option<i64> {
    match map.get(txn, key) {
        Some(Out::Any(Any::Number(n))) => n.as_f64().map(|f| f as i64),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod testdocs {
    use yrs::{
        Any, Doc, Map, MapPrelim, Transact, Xml, XmlElementPrelim, XmlElementRef, XmlFragment,
        XmlTextPrelim, XmlTextRef,
    };

    pub enum Inline<'a> {
        Text(&'a str),
        Code(&'a str),
        Link(&'a str),
        Due(&'a str),
    }

    pub enum Block<'a> {
        Paragraph(Vec<Inline<'a>>),
        Code(&'a str),
        Task(bool, Vec<Inline<'a>>),
    }

    pub fn text(s: &str) -> Block<'_> {
        Block::Paragraph(vec![Inline::Text(s)])
    }

    pub fn page_doc(blocks: &[Block<'_>]) -> Doc {
        let doc = Doc::new();
        let root = doc.get_or_insert_xml_fragment("content");
        let mut txn = doc.transact_mut();
        for block in blocks {
            match block {
                Block::Paragraph(inlines) => {
                    let p = root.push_back(&mut txn, XmlElementPrelim::empty("paragraph"));
                    push_inlines(&mut txn, &p, inlines);
                }
                Block::Code(code) => {
                    let el = root.push_back(&mut txn, XmlElementPrelim::empty("codeBlock"));
                    el.push_back(&mut txn, XmlTextPrelim::new(*code));
                }
                Block::Task(checked, inlines) => {
                    let list = root.push_back(&mut txn, XmlElementPrelim::empty("taskList"));
                    let item = list.push_back(&mut txn, XmlElementPrelim::empty("taskItem"));
                    item.insert_attribute(&mut txn, "checked", Any::Bool(*checked));
                    let p = item.push_back(&mut txn, XmlElementPrelim::empty("paragraph"));
                    push_inlines(&mut txn, &p, inlines);
                }
            }
        }
        drop(txn);
        doc
    }

    fn push_inlines(txn: &mut yrs::TransactionMut, p: &XmlElementRef, inlines: &[Inline<'_>]) {
        for inline in inlines {
            match inline {
                Inline::Text(s) => {
                    p.push_back(txn, XmlTextPrelim::new(*s));
                }
                Inline::Code(s) => {
                    let t: XmlTextRef = p.push_back(txn, XmlTextPrelim::new(""));
                    let attrs = [("code".into(), Any::Map(Default::default()))]
                        .into_iter()
                        .collect();
                    yrs::Text::insert_with_attributes(&t, txn, 0, s, attrs);
                }
                Inline::Link(id) => {
                    let el = p.push_back(txn, XmlElementPrelim::empty("pageLink"));
                    el.insert_attribute(txn, "pageId", *id);
                }
                Inline::Due(date) => {
                    let el = p.push_back(txn, XmlElementPrelim::empty("dueDate"));
                    el.insert_attribute(txn, "date", *date);
                }
            }
        }
    }

    pub struct Entry<'a> {
        pub id: &'a str,
        pub title: &'a str,
        pub parent: Option<&'a str>,
        pub trashed: bool,
    }

    pub fn entry<'a>(id: &'a str, title: &'a str) -> Entry<'a> {
        Entry {
            id,
            title,
            parent: None,
            trashed: false,
        }
    }

    pub fn meta_doc(entries: &[Entry<'_>]) -> Doc {
        let doc = Doc::new();
        set_entries(&doc, entries);
        doc
    }

    pub fn set_entries(doc: &Doc, entries: &[Entry<'_>]) {
        let pages = doc.get_or_insert_map("pages");
        let mut txn = doc.transact_mut();
        for e in entries {
            let parent: Any = e.parent.map_or(Any::Null, Any::from);
            let trashed: Any = if e.trashed {
                Any::from(1_790_000_000_000.0)
            } else {
                Any::Null
            };
            pages.insert(
                &mut txn,
                e.id,
                MapPrelim::from([
                    ("title".to_owned(), Any::from(e.title)),
                    ("icon".to_owned(), Any::from("")),
                    ("parentId".to_owned(), parent),
                    ("order".to_owned(), Any::from("a0")),
                    ("kind".to_owned(), Any::from("page")),
                    ("createdAt".to_owned(), Any::from(1_790_000_000_000.0)),
                    ("trashedAt".to_owned(), trashed),
                ]),
            );
        }
    }

    pub fn set_kind(doc: &Doc, id: &str, kind: &str) {
        let pages = doc.get_or_insert_map("pages");
        let mut txn = doc.transact_mut();
        if let Some(yrs::Out::YMap(entry)) = pages.get(&txn, id) {
            entry.insert(&mut txn, "kind", kind);
        }
    }

    pub fn remove_entry(doc: &Doc, id: &str) {
        let pages = doc.get_or_insert_map("pages");
        pages.remove(&mut doc.transact_mut(), id);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap as Expected;

    #[test]
    fn parent_loops_are_broken_at_the_smallest_id() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../fixtures/tree-cycles.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let mut entries: Vec<PageEntry> = case["pages"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(id, parent)| PageEntry {
                    id: id.clone(),
                    title: String::new(),
                    icon: String::new(),
                    parent_id: parent.as_str().map(Into::into),
                    order: String::new(),
                    kind: "page".into(),
                    created_at: 0,
                    trashed_at: None,
                })
                .collect();
            entries.sort_by(|a, b| a.id.cmp(&b.id));
            break_cycles(&mut entries);
            let got: Expected<String, Option<String>> =
                entries.into_iter().map(|e| (e.id, e.parent_id)).collect();
            let want: Expected<String, Option<String>> = case["parents"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(id, p)| (id.clone(), p.as_str().map(Into::into)))
                .collect();
            assert_eq!(got, want, "{}", case["name"]);
        }
    }

    #[test]
    fn page_entries_never_contain_a_loop() {
        let doc = testdocs::meta_doc(&[
            testdocs::Entry {
                parent: Some("b"),
                ..testdocs::entry("a", "A")
            },
            testdocs::Entry {
                parent: Some("a"),
                ..testdocs::entry("b", "B")
            },
        ]);
        let entries = page_entries(&doc).unwrap();
        assert_eq!(entries[0].parent_id, None);
        assert_eq!(entries[1].parent_id.as_deref(), Some("a"));
    }

    #[test]
    fn finds_attachments_anywhere_in_a_page() {
        let doc = Doc::new();
        let root = doc.get_or_insert_xml_fragment("content");
        {
            let mut txn = doc.transact_mut();
            let img = root.push_back(&mut txn, yrs::XmlElementPrelim::empty("image"));
            img.insert_attribute(&mut txn, "attachment", "a".repeat(64));
            let quote = root.push_back(&mut txn, yrs::XmlElementPrelim::empty("blockquote"));
            let nested = quote.push_back(&mut txn, yrs::XmlElementPrelim::empty("image"));
            nested.insert_attribute(&mut txn, "attachment", "b".repeat(64));
            root.push_back(&mut txn, yrs::XmlElementPrelim::empty("image"));
        }
        let ids: Vec<String> = attachment_ids(&doc).into_iter().collect();
        assert_eq!(ids, ["a".repeat(64), "b".repeat(64)]);
    }

    use super::testdocs::*;
    use super::*;
    use yrs::updates::decoder::Decode;

    fn tags(s: &str) -> Vec<String> {
        scan_tags(s).into_iter().map(|(_, _, n)| n).collect()
    }

    #[test]
    fn finds_tags_at_word_starts_only() {
        assert_eq!(tags("#todo and #Ideas/Later"), ["todo", "ideas/later"]);
        assert_eq!(tags("(#wrapped) [#x]"), ["wrapped", "x"]);
        assert!(tags("issue #42, a#b, https://x.com/#frag, ##").is_empty());
        assert_eq!(tags("#2026-plans"), ["2026-plans"]);
        assert_eq!(tags("#café_ok"), ["café_ok"]);
        assert_eq!(scan_tags("é #ü"), vec![(3, 6, "ü".to_owned())]);
    }

    #[test]
    fn extracts_text_links_tags_and_tasks() {
        let doc = page_doc(&[
            text("Plain words #Alpha"),
            Block::Paragraph(vec![
                Inline::Text("See "),
                Inline::Link("target-1"),
                Inline::Text(" for #beta, not "),
                Inline::Code("#gamma"),
            ]),
            Block::Code("let x = 1; #delta"),
            Block::Task(true, vec![Inline::Text("Done thing")]),
            Block::Task(false, vec![Inline::Text("Open "), Inline::Link("target-2")]),
            Block::Task(
                false,
                vec![
                    Inline::Text("Call "),
                    Inline::Due("2026-10-05"),
                    Inline::Text(" Sam "),
                    Inline::Due("2026-10-09"),
                ],
            ),
        ]);
        let content = page_content(&doc).unwrap();
        assert_eq!(
            content.body,
            "Plain words #Alpha\nSee  for #beta, not #gamma\nlet x = 1; #delta\nDone thing\nOpen\nCall  Sam"
        );
        assert_eq!(content.tags, ["alpha", "beta"]);
        assert_eq!(
            content.links,
            vec![
                LinkRef {
                    target: "target-1".into(),
                    context: format!("See {LINK_OPEN}target-1{LINK_CLOSE} for #beta, not #gamma"),
                },
                LinkRef {
                    target: "target-2".into(),
                    context: format!("Open {LINK_OPEN}target-2{LINK_CLOSE}"),
                },
            ]
        );
        assert_eq!(
            content.tasks,
            vec![
                TaskRef {
                    text: "Done thing".into(),
                    checked: true,
                    due: None,
                },
                TaskRef {
                    text: format!("Open {LINK_OPEN}target-2{LINK_CLOSE}"),
                    checked: false,
                    due: None,
                },
                TaskRef {
                    text: "Call Sam".into(),
                    checked: false,
                    due: Some("2026-10-05".into()),
                },
            ]
        );
    }

    #[test]
    fn docs_without_the_root_are_not_pages_or_workspaces() {
        let page = page_doc(&[text("hi")]);
        assert!(page_entries(&page).is_none());
        let meta = meta_doc(&[entry("a", "A")]);
        assert!(page_content(&meta).is_none());
        let entries = page_entries(&meta).unwrap();
        assert_eq!(entries[0].title, "A");
        assert_eq!(entries[0].created_at, 1_790_000_000_000);
        assert_eq!(entries[0].trashed_at, None);
    }

    #[test]
    fn reads_the_editor_fixture() {
        let bytes = include_bytes!("../fixtures/page.ydoc");
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../fixtures/page.json")).unwrap();
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(yrs::Update::decode_v1(bytes).unwrap())
            .unwrap();
        let content = page_content(&doc).unwrap();
        let open = LINK_OPEN.to_string();
        let close = LINK_CLOSE.to_string();
        let unmark = |s: &str| s.replace(&open, "[[").replace(&close, "]]");
        assert_eq!(content.body, expected["body"].as_str().unwrap());
        let tags: Vec<&str> = expected["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap())
            .collect();
        assert_eq!(content.tags, tags);
        let links: Vec<(String, String)> = content
            .links
            .iter()
            .map(|l| (l.target.clone(), unmark(&l.context)))
            .collect();
        let expected_links: Vec<(String, String)> = expected["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    l["target"].as_str().unwrap().to_owned(),
                    l["context"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        assert_eq!(links, expected_links);
        let tasks: Vec<(String, bool, Option<String>)> = content
            .tasks
            .iter()
            .map(|t| (unmark(&t.text), t.checked, t.due.clone()))
            .collect();
        let expected_tasks: Vec<(String, bool, Option<String>)> = expected["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| {
                (
                    t["text"].as_str().unwrap().to_owned(),
                    t["checked"].as_bool().unwrap(),
                    t["due"].as_str().map(str::to_owned),
                )
            })
            .collect();
        assert_eq!(tasks, expected_tasks);
    }
}
