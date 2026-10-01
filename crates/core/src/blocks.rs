use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use yrs::types::text::YChange;
use yrs::{
    Any, Doc, Map, MapRef, Out, ReadTxn, Text, Transact, TransactionMut, Xml, XmlElementPrelim,
    XmlElementRef, XmlFragment, XmlOut, XmlTextPrelim, XmlTextRef,
};

pub const DEFAULT_CALLOUT_ICON: &str = "💡";

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Vec<Inline>),
    Heading(u8, Vec<Inline>),
    BulletList(Vec<Vec<Block>>),
    OrderedList(u32, Vec<Vec<Block>>),
    TaskList(Vec<TaskItem>),
    Blockquote(Vec<Block>),
    CodeBlock(Option<String>, String),
    Callout(String, Vec<Block>),
    HorizontalRule,
    Details(Vec<Inline>, Vec<Block>),
    Table(Vec<Vec<Cell>>),
    Image(String, String),
    DatabaseView(String, Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaskItem {
    pub checked: bool,
    pub content: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub header: bool,
    pub colspan: u32,
    pub rowspan: u32,
    pub content: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Inline {
    Text(String, Marks),
    PageLink(String),
    DueDate(String),
    HardBreak,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
}

impl Marks {
    pub fn is_plain(&self) -> bool {
        *self == Marks::default()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageBody {
    pub blocks: Vec<Block>,
    pub props: BTreeMap<String, Any>,
}

impl Inline {
    pub fn text(s: impl Into<String>) -> Self {
        Inline::Text(s.into(), Marks::default())
    }
}

impl Cell {
    pub fn new(header: bool, content: Vec<Block>) -> Self {
        Cell {
            header,
            colspan: 1,
            rowspan: 1,
            content,
        }
    }
}

pub fn plain_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(s, _) => out.push_str(s),
            Inline::HardBreak => out.push(' '),
            Inline::PageLink(_) | Inline::DueDate(_) => {}
        }
    }
    out
}

pub fn visit_blocks(blocks: &[Block], f: &mut dyn FnMut(&Block)) {
    for block in blocks {
        f(block);
        match block {
            Block::BulletList(items) | Block::OrderedList(_, items) => {
                items.iter().for_each(|item| visit_blocks(item, f))
            }
            Block::TaskList(items) => items.iter().for_each(|item| visit_blocks(&item.content, f)),
            Block::Blockquote(inner) | Block::Callout(_, inner) | Block::Details(_, inner) => {
                visit_blocks(inner, f)
            }
            Block::Table(rows) => rows
                .iter()
                .flatten()
                .for_each(|cell| visit_blocks(&cell.content, f)),
            _ => {}
        }
    }
}

pub fn read_page(doc: &Doc) -> PageBody {
    let txn = doc.transact();
    let blocks = match txn.get_xml_fragment("content") {
        Some(root) => read_children(&txn, root.children(&txn)),
        None => Vec::new(),
    };
    let props = match txn.get_map("props") {
        Some(map) => read_props(&txn, &map),
        None => BTreeMap::new(),
    };
    PageBody { blocks, props }
}

fn read_props<T: ReadTxn>(txn: &T, map: &MapRef) -> BTreeMap<String, Any> {
    map.iter(txn)
        .filter_map(|(key, value)| match value {
            Out::Any(any) => Some((key.to_owned(), any)),
            _ => None,
        })
        .collect()
}

fn read_children<T: ReadTxn>(txn: &T, children: impl Iterator<Item = XmlOut>) -> Vec<Block> {
    let mut blocks = Vec::new();
    for child in children {
        match child {
            XmlOut::Element(el) => read_block(txn, &el, &mut blocks),
            XmlOut::Fragment(f) => blocks.extend(read_children(txn, f.children(txn))),
            XmlOut::Text(t) => {
                let inlines = read_text(txn, &t, false);
                if !inlines.is_empty() {
                    blocks.push(Block::Paragraph(inlines));
                }
            }
        }
    }
    blocks
}

fn read_block<T: ReadTxn>(txn: &T, el: &XmlElementRef, out: &mut Vec<Block>) {
    let blocks = |el: &XmlElementRef| read_children(txn, el.children(txn));
    let block = match el.tag().as_ref() {
        "paragraph" => Block::Paragraph(read_inline(txn, el)),
        "heading" => Block::Heading(
            attr_number(txn, el, "level").map_or(1, |l| l.clamp(1, 3) as u8),
            read_inline(txn, el),
        ),
        "bulletList" => Block::BulletList(child_elements(txn, el).map(|li| blocks(&li)).collect()),
        "orderedList" => Block::OrderedList(
            attr_number(txn, el, "start").map_or(1, |s| s.max(0) as u32),
            child_elements(txn, el).map(|li| blocks(&li)).collect(),
        ),
        "taskList" => Block::TaskList(
            child_elements(txn, el)
                .map(|li| TaskItem {
                    checked: attr_bool(txn, &li, "checked"),
                    content: blocks(&li),
                })
                .collect(),
        ),
        "blockquote" => Block::Blockquote(blocks(el)),
        "codeBlock" => Block::CodeBlock(
            attr_string(txn, el, "language").filter(|l| !l.is_empty()),
            el.children(txn)
                .map(|child| match child {
                    XmlOut::Text(t) => plain_text(&read_text(txn, &t, true)),
                    _ => String::new(),
                })
                .collect(),
        ),
        "callout" => Block::Callout(
            attr_string(txn, el, "icon").unwrap_or_else(|| DEFAULT_CALLOUT_ICON.to_owned()),
            blocks(el),
        ),
        "horizontalRule" => Block::HorizontalRule,
        "details" => {
            let mut summary = Vec::new();
            let mut content = Vec::new();
            for part in child_elements(txn, el) {
                match part.tag().as_ref() {
                    "detailsSummary" => summary = read_inline(txn, &part),
                    _ => content.extend(blocks(&part)),
                }
            }
            Block::Details(summary, content)
        }
        "table" => Block::Table(
            child_elements(txn, el)
                .map(|row| {
                    child_elements(txn, &row)
                        .map(|cell| Cell {
                            header: cell.tag().as_ref() == "tableHeader",
                            colspan: attr_number(txn, &cell, "colspan")
                                .map_or(1, |n| n.max(1) as u32),
                            rowspan: attr_number(txn, &cell, "rowspan")
                                .map_or(1, |n| n.max(1) as u32),
                            content: blocks(&cell),
                        })
                        .collect()
                })
                .collect(),
        ),
        "image" => match attr_string(txn, el, "attachment") {
            Some(id) => Block::Image(id, attr_string(txn, el, "alt").unwrap_or_default()),
            None => return,
        },
        "databaseView" => match attr_string(txn, el, "databaseId") {
            Some(id) => Block::DatabaseView(id, attr_string(txn, el, "viewId")),
            None => return,
        },
        _ => {
            let inner = blocks(el);
            if inner.is_empty() {
                let inline = read_inline(txn, el);
                if !inline.is_empty() {
                    out.push(Block::Paragraph(inline));
                }
            } else {
                out.extend(inner);
            }
            return;
        }
    };
    out.push(block);
}

fn child_elements<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> impl Iterator<Item = XmlElementRef> {
    el.children(txn).filter_map(|child| match child {
        XmlOut::Element(e) => Some(e),
        _ => None,
    })
}

fn read_inline<T: ReadTxn>(txn: &T, el: &XmlElementRef) -> Vec<Inline> {
    let mut out = Vec::new();
    for child in el.children(txn) {
        match child {
            XmlOut::Text(t) => out.extend(read_text(txn, &t, false)),
            XmlOut::Element(inner) => match inner.tag().as_ref() {
                "pageLink" => {
                    if let Some(id) = attr_string(txn, &inner, "pageId") {
                        out.push(Inline::PageLink(id));
                    }
                }
                "dueDate" => {
                    if let Some(date) = attr_string(txn, &inner, "date") {
                        out.push(Inline::DueDate(date));
                    }
                }
                "hardBreak" => out.push(Inline::HardBreak),
                _ => out.extend(read_inline(txn, &inner)),
            },
            XmlOut::Fragment(_) => {}
        }
    }
    out
}

fn read_text<T: ReadTxn>(txn: &T, text: &XmlTextRef, plain: bool) -> Vec<Inline> {
    let mut out = Vec::new();
    for chunk in text.diff(txn, YChange::identity) {
        let Out::Any(Any::String(s)) = chunk.insert else {
            continue;
        };
        let mut marks = Marks::default();
        if let (Some(attrs), false) = (chunk.attributes.as_ref(), plain) {
            for (key, value) in attrs.iter() {
                let name = key.split("--").next().unwrap_or_default();
                match name {
                    "bold" => marks.bold = true,
                    "italic" => marks.italic = true,
                    "underline" => marks.underline = true,
                    "strike" => marks.strike = true,
                    "code" => marks.code = true,
                    "link" => {
                        if let Any::Map(map) = value
                            && let Some(Any::String(href)) = map.get("href")
                        {
                            marks.link = Some(href.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        out.push(Inline::Text(s.to_string(), marks));
    }
    out
}

fn attr<T: ReadTxn>(txn: &T, el: &XmlElementRef, key: &str) -> Option<Any> {
    match el.get_attribute(txn, key) {
        Some(Out::Any(any)) => Some(any),
        _ => None,
    }
}

fn attr_string<T: ReadTxn>(txn: &T, el: &XmlElementRef, key: &str) -> Option<String> {
    match attr(txn, el, key)? {
        Any::String(s) => Some(s.to_string()),
        _ => None,
    }
}

fn attr_number<T: ReadTxn>(txn: &T, el: &XmlElementRef, key: &str) -> Option<i64> {
    match attr(txn, el, key)? {
        Any::Number(n) => n.as_f64().map(|f| f as i64),
        Any::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn attr_bool<T: ReadTxn>(txn: &T, el: &XmlElementRef, key: &str) -> bool {
    match attr(txn, el, key) {
        Some(Any::Bool(b)) => b,
        Some(Any::String(s)) => s.as_ref() == "true",
        _ => false,
    }
}

pub fn write_page(doc: &Doc, body: &PageBody) {
    let root = doc.get_or_insert_xml_fragment("content");
    let props = doc.get_or_insert_map("props");
    let utf16 = doc.offset_kind() == yrs::OffsetKind::Utf16;
    let mut txn = doc.transact_mut();
    for block in &body.blocks {
        let el = root.push_back(&mut txn, XmlElementPrelim::empty(block_tag(block)));
        write_block(&mut txn, &el, block, utf16);
    }
    for (key, value) in &body.props {
        props.insert(&mut txn, key.as_str(), value.clone());
    }
}

fn block_tag(block: &Block) -> &'static str {
    match block {
        Block::Paragraph(_) => "paragraph",
        Block::Heading(..) => "heading",
        Block::BulletList(_) => "bulletList",
        Block::OrderedList(..) => "orderedList",
        Block::TaskList(_) => "taskList",
        Block::Blockquote(_) => "blockquote",
        Block::CodeBlock(..) => "codeBlock",
        Block::Callout(..) => "callout",
        Block::HorizontalRule => "horizontalRule",
        Block::Details(..) => "details",
        Block::Table(_) => "table",
        Block::Image(..) => "image",
        Block::DatabaseView(..) => "databaseView",
    }
}

fn write_blocks(txn: &mut TransactionMut, parent: &XmlElementRef, blocks: &[Block], utf16: bool) {
    if blocks.is_empty() {
        parent.push_back(txn, XmlElementPrelim::empty("paragraph"));
    }
    for block in blocks {
        let el = parent.push_back(txn, XmlElementPrelim::empty(block_tag(block)));
        write_block(txn, &el, block, utf16);
    }
}

fn write_item(txn: &mut TransactionMut, item: &XmlElementRef, blocks: &[Block], utf16: bool) {
    if !matches!(blocks.first(), Some(Block::Paragraph(_))) {
        item.push_back(txn, XmlElementPrelim::empty("paragraph"));
    }
    if !blocks.is_empty() {
        write_blocks(txn, item, blocks, utf16);
    }
}

fn number(n: impl Into<f64>) -> Any {
    Any::Number(yrs::any::Number::Float(n.into()))
}

fn write_block(txn: &mut TransactionMut, el: &XmlElementRef, block: &Block, utf16: bool) {
    match block {
        Block::Paragraph(inlines) => write_inline(txn, el, inlines, utf16),
        Block::Heading(level, inlines) => {
            el.insert_attribute(txn, "level", number(*level));
            write_inline(txn, el, inlines, utf16);
        }
        Block::BulletList(items) => {
            for item in items {
                let li = el.push_back(txn, XmlElementPrelim::empty("listItem"));
                write_item(txn, &li, item, utf16);
            }
        }
        Block::OrderedList(start, items) => {
            el.insert_attribute(txn, "start", number(*start));
            for item in items {
                let li = el.push_back(txn, XmlElementPrelim::empty("listItem"));
                write_item(txn, &li, item, utf16);
            }
        }
        Block::TaskList(items) => {
            for item in items {
                let li = el.push_back(txn, XmlElementPrelim::empty("taskItem"));
                li.insert_attribute(txn, "checked", Any::Bool(item.checked));
                write_item(txn, &li, &item.content, utf16);
            }
        }
        Block::Blockquote(inner) => write_blocks(txn, el, inner, utf16),
        Block::CodeBlock(language, text) => {
            if let Some(language) = language {
                el.insert_attribute(txn, "language", language.as_str());
            }
            if !text.is_empty() {
                el.push_back(txn, XmlTextPrelim::new(text.as_str()));
            }
        }
        Block::Callout(icon, inner) => {
            el.insert_attribute(txn, "icon", icon.as_str());
            write_blocks(txn, el, inner, utf16);
        }
        Block::HorizontalRule => {}
        Block::Details(summary, content) => {
            let s = el.push_back(txn, XmlElementPrelim::empty("detailsSummary"));
            write_inline(txn, &s, summary, utf16);
            let c = el.push_back(txn, XmlElementPrelim::empty("detailsContent"));
            write_blocks(txn, &c, content, utf16);
        }
        Block::Table(rows) => {
            for row in rows {
                let tr = el.push_back(txn, XmlElementPrelim::empty("tableRow"));
                for cell in row {
                    let tag = if cell.header {
                        "tableHeader"
                    } else {
                        "tableCell"
                    };
                    let td = tr.push_back(txn, XmlElementPrelim::empty(tag));
                    td.insert_attribute(txn, "colspan", number(cell.colspan));
                    td.insert_attribute(txn, "rowspan", number(cell.rowspan));
                    write_blocks(txn, &td, &cell.content, utf16);
                }
            }
        }
        Block::Image(attachment, alt) => {
            el.insert_attribute(txn, "attachment", attachment.as_str());
            el.insert_attribute(txn, "alt", alt.as_str());
        }
        Block::DatabaseView(database, view) => {
            el.insert_attribute(txn, "databaseId", database.as_str());
            el.insert_attribute(txn, "viewId", view.as_deref().map_or(Any::Null, Any::from));
        }
    }
}

fn write_inline(txn: &mut TransactionMut, el: &XmlElementRef, inlines: &[Inline], utf16: bool) {
    let mut runs: Vec<(&str, &Marks)> = Vec::new();
    let flush = |txn: &mut TransactionMut, runs: &mut Vec<(&str, &Marks)>| {
        if runs.is_empty() {
            return;
        }
        let all: String = runs.iter().map(|(s, _)| *s).collect();
        let text = el.push_back(txn, XmlTextPrelim::new(all.as_str()));
        let mut at = 0u32;
        for (s, marks) in runs.drain(..) {
            let len = if utf16 {
                s.encode_utf16().count()
            } else {
                s.len()
            } as u32;
            if !marks.is_plain() {
                text.format(txn, at, len, mark_attrs(marks));
            }
            at += len;
        }
    };
    for inline in inlines {
        match inline {
            Inline::Text(s, marks) if !s.is_empty() => runs.push((s, marks)),
            Inline::Text(..) => {}
            Inline::PageLink(id) => {
                flush(txn, &mut runs);
                let link = el.push_back(txn, XmlElementPrelim::empty("pageLink"));
                link.insert_attribute(txn, "pageId", id.as_str());
            }
            Inline::DueDate(date) => {
                flush(txn, &mut runs);
                let due = el.push_back(txn, XmlElementPrelim::empty("dueDate"));
                due.insert_attribute(txn, "date", date.as_str());
            }
            Inline::HardBreak => {
                flush(txn, &mut runs);
                el.push_back(txn, XmlElementPrelim::empty("hardBreak"));
            }
        }
    }
    flush(txn, &mut runs);
}

fn mark_attrs(marks: &Marks) -> yrs::types::Attrs {
    let empty = || Any::Map(Arc::new(HashMap::new()));
    let mut attrs = yrs::types::Attrs::new();
    for (on, name) in [
        (marks.bold, "bold"),
        (marks.italic, "italic"),
        (marks.underline, "underline"),
        (marks.strike, "strike"),
        (marks.code, "code"),
    ] {
        if on {
            attrs.insert(name.into(), empty());
        }
    }
    if let Some(href) = &marks.link {
        let map = HashMap::from([("href".to_owned(), Any::from(href.as_str()))]);
        attrs.insert("link".into(), Any::Map(Arc::new(map)));
    }
    attrs
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrs::updates::decoder::Decode;

    fn bold() -> Marks {
        Marks {
            bold: true,
            ..Marks::default()
        }
    }

    pub(crate) fn fixture_doc() -> Doc {
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(yrs::Update::decode_v1(include_bytes!("../fixtures/page.ydoc")).unwrap())
            .unwrap();
        doc
    }

    #[test]
    fn written_pages_read_back_the_same() {
        let body = PageBody {
            blocks: vec![
                Block::Heading(2, vec![Inline::text("Title")]),
                Block::Paragraph(vec![
                    Inline::text("plain "),
                    Inline::Text("bold".into(), bold()),
                    Inline::text(" and "),
                    Inline::Text(
                        "a link".into(),
                        Marks {
                            link: Some("https://example.com".into()),
                            italic: true,
                            ..Marks::default()
                        },
                    ),
                    Inline::HardBreak,
                    Inline::PageLink("p1".into()),
                    Inline::text(" after"),
                ]),
                Block::TaskList(vec![TaskItem {
                    checked: true,
                    content: vec![Block::Paragraph(vec![
                        Inline::text("done "),
                        Inline::DueDate("2026-10-05".into()),
                    ])],
                }]),
                Block::OrderedList(3, vec![vec![Block::Paragraph(vec![Inline::text("three")])]]),
                Block::CodeBlock(Some("rust".into()), "fn main() {}\n".into()),
                Block::Callout(
                    "⚠️".into(),
                    vec![Block::Paragraph(vec![Inline::text("careful")])],
                ),
                Block::Details(
                    vec![Inline::text("More")],
                    vec![Block::Paragraph(vec![Inline::text("hidden")])],
                ),
                Block::Table(vec![
                    vec![Cell::new(
                        true,
                        vec![Block::Paragraph(vec![Inline::text("H")])],
                    )],
                    vec![Cell::new(
                        false,
                        vec![Block::Paragraph(vec![Inline::text("c")])],
                    )],
                ]),
                Block::Image("ab".repeat(32), "alt".into()),
                Block::HorizontalRule,
                Block::DatabaseView("db1".into(), Some("v1".into())),
                Block::DatabaseView("db2".into(), None),
            ],
            props: BTreeMap::from([("status".to_owned(), Any::from("draft"))]),
        };
        let doc = Doc::new();
        write_page(&doc, &body);
        assert_eq!(read_page(&doc), body);
    }

    #[test]
    fn reads_inline_databases_written_by_the_editor() {
        let doc = Doc::new();
        doc.transact_mut()
            .apply_update(
                yrs::Update::decode_v1(include_bytes!("../fixtures/database-view.ydoc")).unwrap(),
            )
            .unwrap();
        assert_eq!(
            read_page(&doc).blocks,
            vec![
                Block::Paragraph(vec![Inline::text("Reading list:")]),
                Block::DatabaseView("p-db".into(), Some("v-board".into())),
                Block::DatabaseView("p-db2".into(), None),
            ]
        );
    }

    #[test]
    fn containers_always_get_a_first_paragraph() {
        let doc = Doc::new();
        write_page(
            &doc,
            &PageBody {
                blocks: vec![
                    Block::BulletList(vec![vec![]]),
                    Block::Blockquote(vec![]),
                    Block::TaskList(vec![TaskItem {
                        checked: false,
                        content: vec![Block::CodeBlock(None, "x".into())],
                    }]),
                ],
                props: BTreeMap::new(),
            },
        );
        let read = read_page(&doc).blocks;
        assert_eq!(
            read[0],
            Block::BulletList(vec![vec![Block::Paragraph(vec![])]])
        );
        assert_eq!(read[1], Block::Blockquote(vec![Block::Paragraph(vec![])]));
        assert_eq!(
            read[2],
            Block::TaskList(vec![TaskItem {
                checked: false,
                content: vec![Block::Paragraph(vec![]), Block::CodeBlock(None, "x".into())],
            }])
        );
    }

    #[test]
    fn reads_the_editor_fixture() {
        let body = read_page(&fixture_doc());
        assert_eq!(
            body.blocks[0],
            Block::Heading(2, vec![Inline::text("Trip plan #Travel")])
        );
        assert!(matches!(&body.blocks[4], Block::OrderedList(3, items) if items[0].len() == 2));
        let Block::TaskList(tasks) = &body.blocks[5] else {
            panic!("{:?}", body.blocks[5]);
        };
        assert!(tasks[0].checked);
        assert!(!tasks[1].checked);
        assert!(matches!(&body.blocks[6], Block::CodeBlock(Some(l), _) if l == "js"));
    }
}
