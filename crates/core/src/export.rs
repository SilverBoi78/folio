use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use yrs::Any;

use crate::attachments::{self, AttachmentStore};
use crate::blocks::{self, Block, Cell, Inline, PageBody};
use crate::database::{self, Schema};
use crate::extract::{self, PageEntry};
use crate::layout::{ATTACHMENTS_DIR, Layout, PlannedPage, encode_path, relative_path, sanitize};
use crate::markdown::{self, LinkContext, LinkedPage, display_title, frontmatter};
use crate::zip::Zip;
use crate::{DocStore, Error, Result, html};

pub const FRONTMATTER_KEYS: &[&str] = &["id", "created", "title", "icon"];
pub const TEMPLATE_KEY: &str = "template";
const INDEX_STEM: &str = "index";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Html,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Format::Markdown => "md",
            Format::Html => "html",
        }
    }

    fn reserved(self) -> &'static [&'static str] {
        match self {
            Format::Markdown => &[ATTACHMENTS_DIR],
            Format::Html => &[ATTACHMENTS_DIR, INDEX_STEM],
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rendered {
    pub text: String,
    pub images: BTreeSet<String>,
    pub links: BTreeSet<String>,
    pub docs: BTreeSet<String>,
}

pub struct Prepared {
    pub props: frontmatter::Entries,
    pub blocks: Vec<Block>,
    pub docs: BTreeSet<String>,
}

pub struct Databases<'a> {
    store: &'a DocStore,
    schemas: RefCell<HashMap<String, Option<Rc<Schema>>>>,
}

impl<'a> Databases<'a> {
    pub fn new(store: &'a DocStore) -> Self {
        Self {
            store,
            schemas: RefCell::default(),
        }
    }

    fn schema(&self, database_id: &str) -> Result<Rc<Schema>> {
        if let Some(cached) = self.schemas.borrow().get(database_id) {
            return Ok(cached.clone().unwrap_or_default());
        }
        let schema = database::read_schema(&self.store.load(database_id)?).map(Rc::new);
        self.schemas
            .borrow_mut()
            .insert(database_id.to_owned(), schema.clone());
        Ok(schema.unwrap_or_default())
    }

    pub fn prepare(
        &self,
        entries: &HashMap<String, PageEntry>,
        page_id: &str,
        rows: &[&str],
        body: PageBody,
    ) -> Result<Prepared> {
        let is_database = |id: &str| entries.get(id).is_some_and(|e| e.kind == "database");
        let mut docs = BTreeSet::new();
        let parent = entries.get(page_id).and_then(|e| e.parent_id.as_deref());
        let props = match parent.filter(|p| is_database(p)) {
            Some(database) => {
                docs.insert(database.to_owned());
                self.schema(database)?.frontmatter(&body.props)
            }
            None => body
                .props
                .iter()
                .filter(|(key, _)| !FRONTMATTER_KEYS.contains(&key.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        };
        let mut blocks = body.blocks;
        if is_database(page_id) && !rows.is_empty() {
            let schema = self.schema(page_id)?;
            let mut loaded = Vec::new();
            for row in rows {
                docs.insert((*row).to_owned());
                loaded.push((*row, blocks::read_page(&self.store.load(row)?).props));
            }
            blocks.push(rows_table(&schema, &loaded));
        }
        Ok(Prepared {
            props,
            blocks,
            docs,
        })
    }
}

fn rows_table(schema: &Schema, rows: &[(&str, BTreeMap<String, Any>)]) -> Block {
    let columns: Vec<&database::Property> = schema
        .properties
        .iter()
        .filter(|p| !p.kind.is_auto())
        .collect();
    let text = |s: &str| vec![Block::Paragraph(vec![Inline::text(s)])];
    let mut header = vec![Cell::new(true, text("Name"))];
    header.extend(columns.iter().map(|p| Cell::new(true, text(&p.name))));
    let mut table = vec![header];
    for (id, props) in rows {
        let mut row = vec![Cell::new(
            false,
            vec![Block::Paragraph(vec![Inline::PageLink((*id).to_owned())])],
        )];
        row.extend(columns.iter().map(|p| {
            let value = props.get(&p.id).map(|v| p.display(v)).unwrap_or_default();
            Cell::new(false, text(&value))
        }));
        table.push(row);
    }
    Block::Table(table)
}

#[derive(Debug, Default)]
pub struct Bundle {
    pub files: Vec<(String, String)>,
    pub images: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub pages: usize,
    pub images: usize,
}

#[derive(Debug)]
pub struct SinglePage {
    pub file_name: String,
    pub text: String,
    pub images: BTreeSet<String>,
}

pub struct Images<'a> {
    store: &'a AttachmentStore,
    mimes: RefCell<HashMap<String, Option<&'static str>>>,
}

impl<'a> Images<'a> {
    pub fn new(store: &'a AttachmentStore) -> Self {
        Self {
            store,
            mimes: RefCell::default(),
        }
    }

    pub fn resume(store: &'a AttachmentStore, known: HashMap<String, &'static str>) -> Self {
        let mimes = known.into_iter().map(|(id, mime)| (id, Some(mime)));
        Self {
            store,
            mimes: RefCell::new(mimes.collect()),
        }
    }

    pub fn into_known(self) -> HashMap<String, &'static str> {
        let mimes = self.mimes.into_inner();
        mimes
            .into_iter()
            .filter_map(|(id, mime)| Some((id, mime?)))
            .collect()
    }

    pub fn mime(&self, id: &str) -> Option<&'static str> {
        if let Some(known) = self.mimes.borrow().get(id) {
            return *known;
        }
        let mime = self.store.mime(id).ok().flatten();
        self.mimes.borrow_mut().insert(id.to_owned(), mime);
        mime
    }

    pub fn file_name(&self, id: &str) -> String {
        match self.mime(id) {
            Some(mime) => format!("{id}.{}", attachments::extension(mime)),
            None => id.to_owned(),
        }
    }

    pub fn path(&self, id: &str) -> String {
        format!("{ATTACHMENTS_DIR}/{}", self.file_name(id))
    }

    pub fn copy_into(&self, ids: &BTreeSet<String>, dest: &Path) -> Result<usize> {
        let dir = dest.join(ATTACHMENTS_DIR);
        let mut copied = 0;
        for id in ids {
            let Some(_) = self.mime(id) else {
                continue;
            };
            fs::create_dir_all(&dir)?;
            let target = dir.join(self.file_name(id));
            if !target.exists() {
                fs::copy(self.store.file(id)?, &target)?;
            }
            copied += 1;
        }
        Ok(copied)
    }
}

pub struct PageContext<'a> {
    layout: &'a Layout,
    entries: &'a HashMap<String, PageEntry>,
    dir: Vec<String>,
    ext: &'static str,
    image: Box<dyn Fn(&str) -> String + 'a>,
    images: RefCell<BTreeSet<String>>,
    links: RefCell<BTreeSet<String>>,
}

impl<'a> PageContext<'a> {
    pub fn new(
        layout: &'a Layout,
        entries: &'a HashMap<String, PageEntry>,
        dir: Vec<String>,
        ext: &'static str,
        image: Box<dyn Fn(&str) -> String + 'a>,
    ) -> Self {
        Self {
            layout,
            entries,
            dir,
            ext,
            image,
            images: RefCell::default(),
            links: RefCell::default(),
        }
    }

    pub fn in_layout(
        layout: &'a Layout,
        entries: &'a HashMap<String, PageEntry>,
        page: &PlannedPage,
        format: Format,
        images: &'a Images<'a>,
    ) -> Self {
        let dir = page.dir.clone();
        let from = dir.clone();
        Self::new(
            layout,
            entries,
            dir,
            format.ext(),
            Box::new(move |id| encode_path(&relative_path(&from, &images.path(id)))),
        )
    }

    pub fn finish(self, text: String, docs: BTreeSet<String>) -> Rendered {
        Rendered {
            text,
            images: self.images.into_inner(),
            links: self.links.into_inner(),
            docs,
        }
    }
}

impl LinkContext for PageContext<'_> {
    fn page(&self, page_id: &str) -> Option<LinkedPage> {
        self.links.borrow_mut().insert(page_id.to_owned());
        if let Some(target) = self.layout.get(page_id) {
            return Some(LinkedPage {
                title: target.title.clone(),
                wiki: target.wiki.clone(),
                href: Some(encode_path(&relative_path(
                    &self.dir,
                    &target.path(self.ext),
                ))),
            });
        }
        let entry = self.entries.get(page_id)?;
        Some(LinkedPage {
            title: entry.title.clone(),
            wiki: sanitize(&entry.title),
            href: None,
        })
    }

    fn image_src(&self, attachment: &str) -> String {
        self.images.borrow_mut().insert(attachment.to_owned());
        (self.image)(attachment)
    }
}

pub fn load_entries(store: &DocStore, workspace_id: &str) -> Result<Vec<PageEntry>> {
    let doc = store.load(workspace_id)?;
    Ok(extract::page_entries(&doc).unwrap_or_default())
}

pub fn entry_map(entries: &[PageEntry]) -> HashMap<String, PageEntry> {
    entries.iter().map(|e| (e.id.clone(), e.clone())).collect()
}

pub fn markdown_file(
    page: &PlannedPage,
    props: &frontmatter::Entries,
    blocks: &[Block],
    ctx: &dyn LinkContext,
) -> String {
    let mut fm: frontmatter::Entries = vec![
        ("id".into(), Any::from(page.id.as_str())),
        (
            "created".into(),
            Any::from(crate::time::format_iso(page.created_at)),
        ),
    ];
    if page.needs_title() {
        fm.push(("title".into(), Any::from(page.title.as_str())));
    }
    if !page.icon.is_empty() {
        fm.push(("icon".into(), Any::from(page.icon.as_str())));
    }
    if page.template {
        fm.push((TEMPLATE_KEY.into(), Any::Bool(true)));
    }
    fm.extend(
        props
            .iter()
            .filter(|(key, _)| !(page.template && key == TEMPLATE_KEY))
            .cloned(),
    );
    let body = markdown::to_markdown(blocks, ctx);
    let fm = frontmatter::write(&fm);
    if body.is_empty() {
        fm
    } else {
        format!("{fm}\n{body}")
    }
}

pub fn html_file(title: &str, icon: &str, blocks: &[Block], ctx: &dyn LinkContext) -> String {
    html::document(
        display_title(title),
        icon,
        &html::render_blocks(blocks, ctx),
    )
}

pub fn render_in_layout(
    layout: &Layout,
    entries: &HashMap<String, PageEntry>,
    page: &PlannedPage,
    body: PageBody,
    format: Format,
    images: &Images<'_>,
    databases: &Databases<'_>,
) -> Result<Rendered> {
    let rows: Vec<&str> = layout.children(page).map(|c| c.id.as_str()).collect();
    let prepared = databases.prepare(entries, &page.id, &rows, body)?;
    let ctx = PageContext::in_layout(layout, entries, page, format, images);
    let text = match format {
        Format::Markdown => markdown_file(page, &prepared.props, &prepared.blocks, &ctx),
        Format::Html => html_file(&page.title, &page.icon, &prepared.blocks, &ctx),
    };
    Ok(ctx.finish(text, prepared.docs))
}

pub fn workspace(
    store: &DocStore,
    attachments: &AttachmentStore,
    workspace_id: &str,
    name: &str,
    format: Format,
) -> Result<Bundle> {
    let entries = load_entries(store, workspace_id)?;
    let map = entry_map(&entries);
    let layout = Layout::plan(&entries, format.reserved());
    let images = Images::new(attachments);
    let databases = Databases::new(store);
    let mut bundle = Bundle::default();
    for page in layout.pages() {
        let body = blocks::read_page(&store.load(&page.id)?);
        let rendered = render_in_layout(&layout, &map, page, body, format, &images, &databases)?;
        bundle.images.extend(rendered.images);
        bundle.files.push((page.path(format.ext()), rendered.text));
    }
    if format == Format::Html {
        bundle
            .files
            .push((format!("{INDEX_STEM}.html"), index_html(&layout, name)));
    }
    Ok(bundle)
}

fn index_html(layout: &Layout, name: &str) -> String {
    fn list<'a>(layout: &Layout, pages: impl Iterator<Item = &'a PlannedPage>) -> String {
        let mut out = String::from("<ul>\n");
        for page in pages {
            let icon = if page.icon.is_empty() {
                String::new()
            } else {
                format!("{} ", html::escape(&page.icon))
            };
            out.push_str(&format!(
                "<li><a href=\"{}\">{icon}{}</a>",
                html::escape(&encode_path(&page.path("html"))),
                html::escape(display_title(&page.title))
            ));
            if !page.children.is_empty() {
                out.push('\n');
                out.push_str(&list(layout, layout.children(page)));
            }
            out.push_str("</li>\n");
        }
        out.push_str("</ul>\n");
        out
    }
    html::document(
        name,
        "",
        &format!("<nav>\n{}</nav>\n", list(layout, layout.roots())),
    )
}

pub fn write_bundle(
    bundle: &Bundle,
    attachments: &AttachmentStore,
    dest: &Path,
) -> Result<Summary> {
    fs::create_dir_all(dest)?;
    for (path, text) in &bundle.files {
        let target = dest.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, text)?;
    }
    let images = Images::new(attachments).copy_into(&bundle.images, dest)?;
    let pages = bundle
        .files
        .iter()
        .filter(|(p, _)| p != "index.html")
        .count();
    Ok(Summary { pages, images })
}

pub fn single_page(
    store: &DocStore,
    attachments: &AttachmentStore,
    workspace_id: &str,
    page_id: &str,
    format: Format,
) -> Result<SinglePage> {
    let entries = load_entries(store, workspace_id)?;
    let map = entry_map(&entries);
    let layout = Layout::plan(&entries, format.reserved());
    let entry = map.get(page_id);
    let mut page = layout.get(page_id).cloned().unwrap_or_else(|| PlannedPage {
        id: page_id.to_owned(),
        title: entry.map(|e| e.title.trim().to_owned()).unwrap_or_default(),
        icon: entry.map(|e| e.icon.clone()).unwrap_or_default(),
        template: entry.is_some_and(|e| e.kind == "template"),
        created_at: entry.map_or(0, |e| e.created_at),
        dir: Vec::new(),
        stem: String::new(),
        wiki: String::new(),
        children: Vec::new(),
    });
    page.stem = sanitize(&page.title);
    page.dir = Vec::new();
    let rows: Vec<&str> = layout
        .get(page_id)
        .map(|p| layout.children(p).map(|c| c.id.as_str()).collect())
        .unwrap_or_default();
    let body = blocks::read_page(&store.load(page_id)?);
    let prepared = Databases::new(store).prepare(&map, page_id, &rows, body)?;
    let images = Images::new(attachments);
    let image: Box<dyn Fn(&str) -> String> = match format {
        Format::Markdown => Box::new(|id| encode_path(&images.path(id))),
        Format::Html => Box::new(|id| data_uri(attachments, id)),
    };
    let ctx = PageContext::new(&layout, &map, Vec::new(), format.ext(), image);
    let text = match format {
        Format::Markdown => markdown_file(&page, &prepared.props, &prepared.blocks, &ctx),
        Format::Html => html_file(&page.title, &page.icon, &prepared.blocks, &ctx),
    };
    let rendered = ctx.finish(text, prepared.docs);
    Ok(SinglePage {
        file_name: format!("{}.{}", page.stem, format.ext()),
        text: rendered.text,
        images: if format == Format::Markdown {
            rendered.images
        } else {
            BTreeSet::new()
        },
    })
}

pub fn page_text(
    store: &DocStore,
    attachments: &AttachmentStore,
    workspace_id: &str,
    page_id: &str,
) -> Result<(String, String)> {
    let title = load_entries(store, workspace_id)?
        .into_iter()
        .find(|e| e.id == page_id)
        .map(|e| display_title(&e.title).to_owned())
        .unwrap_or_default();
    let page = single_page(store, attachments, workspace_id, page_id, Format::Markdown)?;
    let (_, body) = frontmatter::split(&page.text);
    let is_image =
        |block: &&str| block.starts_with("![") && block.contains(&format!("]({ATTACHMENTS_DIR}/"));
    let body: Vec<&str> = body
        .trim()
        .split("\n\n")
        .filter(|block| !is_image(block))
        .collect();
    let text = format!("{title}\n\n{}", body.join("\n\n"));
    Ok((title, text.trim().to_owned()))
}

pub fn zip_bundle(
    files: &[(String, String)],
    images: &BTreeSet<String>,
    attachments: &AttachmentStore,
) -> Result<(Vec<u8>, usize)> {
    let mut zip = Zip::default();
    let too_big = || Error::from(std::io::Error::from(std::io::ErrorKind::FileTooLarge));
    for (path, text) in files {
        if !zip.add(path, text.as_bytes()) {
            return Err(too_big());
        }
    }
    let names = Images::new(attachments);
    let mut copied = 0;
    for id in images {
        if let Some((bytes, _)) = attachments.get(id)? {
            if !zip.add(&names.path(id), &bytes) {
                return Err(too_big());
            }
            copied += 1;
        }
    }
    Ok((zip.finish(), copied))
}

pub fn write_single(
    page: &SinglePage,
    attachments: &AttachmentStore,
    file: &Path,
) -> Result<Summary> {
    fs::write(file, &page.text)?;
    let dir = file.parent().unwrap_or(Path::new("."));
    let images = Images::new(attachments).copy_into(&page.images, dir)?;
    Ok(Summary { pages: 1, images })
}

fn data_uri(attachments: &AttachmentStore, id: &str) -> String {
    match attachments.get(id) {
        Ok(Some((bytes, mime))) => format!("data:{mime};base64,{}", base64(&bytes)),
        _ => String::new(),
    }
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn unique_dir(parent: &Path, name: &str) -> PathBuf {
    let base = sanitize(name);
    let mut candidate = parent.join(&base);
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;
    use yrs::{ArrayPrelim, Doc, In, Map, MapPrelim, ReadTxn, StateVector, Transact};

    fn put(store: &DocStore, id: &str, doc: &Doc) {
        let update = doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        store.apply_update(id, &update).unwrap();
    }

    fn page(title: &str, parent: Option<&str>, order: &str, kind: &str) -> MapPrelim {
        MapPrelim::from_iter([
            ("title", In::from(Any::from(title))),
            ("icon", In::from(Any::from(""))),
            ("parentId", In::from(parent.map_or(Any::Null, Any::from))),
            ("order", In::from(Any::from(order))),
            ("kind", In::from(Any::from(kind))),
            ("createdAt", In::from(Any::from(1_790_000_000_000.0))),
            ("trashedAt", In::from(Any::Null)),
        ])
    }

    fn property(name: &str, kind: &str, order: &str, options: &[(&str, &str)]) -> MapPrelim {
        let options: ArrayPrelim = options
            .iter()
            .map(|(id, name)| {
                In::from(MapPrelim::from_iter([
                    ("id", In::from(Any::from(*id))),
                    ("name", In::from(Any::from(*name))),
                    ("color", In::from(Any::from("green"))),
                ]))
            })
            .collect();
        MapPrelim::from_iter([
            ("name", In::from(Any::from(name))),
            ("type", In::from(Any::from(kind))),
            ("order", In::from(Any::from(order))),
            ("options", In::from(options)),
        ])
    }

    #[test]
    fn databases_export_their_rows_as_a_table_and_rows_as_properties() {
        let dir = tempfile::tempdir().unwrap();
        let store = DocStore::open_in_memory().unwrap();
        let attachments = AttachmentStore::open(dir.path()).unwrap();
        let meta = Doc::new();
        let pages = meta.get_or_insert_map("pages");
        {
            let mut txn = meta.transact_mut();
            pages.insert(&mut txn, "db", page("Reading list", None, "a0", "database"));
            pages.insert(&mut txn, "r1", page("Dune", Some("db"), "a0", "page"));
            pages.insert(
                &mut txn,
                "r2",
                page("Emma | Austen", Some("db"), "a1", "page"),
            );
        }
        put(&store, "ws", &meta);

        let db = Doc::new();
        let schema = db.get_or_insert_map("schema");
        {
            let mut txn = db.transact_mut();
            schema.insert(
                &mut txn,
                "s",
                property(
                    "Status",
                    "select",
                    "a0",
                    &[("o1", "Reading"), ("o2", "Done")],
                ),
            );
            schema.insert(&mut txn, "n", property("Rating", "number", "a1", &[]));
            schema.insert(&mut txn, "c", property("Created", "created", "a2", &[]));
            schema.insert(&mut txn, "x", property("Started", "date", "a3", &[]));
        }
        put(&store, "db", &db);
        let r1 = Doc::new();
        let props = r1.get_or_insert_map("props");
        {
            let mut txn = r1.transact_mut();
            props.insert(&mut txn, "s", "o2");
            props.insert(&mut txn, "n", 4.5);
            props.insert(&mut txn, "x", "2026-09-01");
        }
        put(&store, "r1", &r1);

        let bundle = workspace(&store, &attachments, "ws", "Notes", Format::Markdown).unwrap();
        let file = |path: &str| {
            bundle
                .files
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, text)| text.as_str())
                .unwrap_or_else(|| panic!("{path} missing"))
        };
        assert_eq!(
            file("Reading list.md"),
            "---\nid: db\ncreated: 2026-09-21T14:13:20Z\n---\n\n\
             | Name | Status | Rating | Started |\n\
             | --- | --- | --- | --- |\n\
             | [[Dune]] | Done | 4.5 | 2026-09-01 |\n\
             | [[Emma - Austen]] |  |  |  |\n"
        );
        assert_eq!(
            file("Reading list/Dune.md"),
            "---\nid: r1\ncreated: 2026-09-21T14:13:20Z\nStatus: Done\nRating: 4.5\nStarted: 2026-09-01\n---\n"
        );

        let html = workspace(&store, &attachments, "ws", "Notes", Format::Html).unwrap();
        let (_, page) = html
            .files
            .iter()
            .find(|(p, _)| p == "Reading list.html")
            .unwrap();
        assert!(page.contains("<th>Status</th>"), "{page}");
        assert!(page.contains("<a class=\"page-link\" href=\"Reading%20list/Dune.html\">Dune</a></td><td>Done</td>"), "{page}");
    }

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xff, 0xfe]), "//4=");
    }
}
