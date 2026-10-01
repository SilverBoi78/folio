use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use yrs::Any;

use crate::attachments::{self, AttachmentStore};
use crate::blocks::{self, PageBody};
use crate::extract::{self, PageEntry};
use crate::layout::{ATTACHMENTS_DIR, Layout, PlannedPage, encode_path, relative_path, sanitize};
use crate::markdown::{self, LinkContext, LinkedPage, display_title, frontmatter};
use crate::{DocStore, Result, html};

pub const FRONTMATTER_KEYS: &[&str] = &["id", "created", "title", "icon"];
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

    pub fn mime(&self, id: &str) -> Option<&'static str> {
        *self
            .mimes
            .borrow_mut()
            .entry(id.to_owned())
            .or_insert_with(|| self.store.mime(id).ok().flatten())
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

    pub fn finish(self, text: String) -> Rendered {
        Rendered {
            text,
            images: self.images.into_inner(),
            links: self.links.into_inner(),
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

pub fn markdown_file(page: &PlannedPage, body: &PageBody, ctx: &dyn LinkContext) -> String {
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
    for (key, value) in &body.props {
        if !FRONTMATTER_KEYS.contains(&key.as_str()) {
            fm.push((key.clone(), value.clone()));
        }
    }
    let body = markdown::to_markdown(&body.blocks, ctx);
    let fm = frontmatter::write(&fm);
    if body.is_empty() {
        fm
    } else {
        format!("{fm}\n{body}")
    }
}

pub fn html_file(title: &str, icon: &str, body: &PageBody, ctx: &dyn LinkContext) -> String {
    html::document(
        display_title(title),
        icon,
        &html::render_blocks(&body.blocks, ctx),
    )
}

pub fn render_in_layout(
    layout: &Layout,
    entries: &HashMap<String, PageEntry>,
    page: &PlannedPage,
    body: &PageBody,
    format: Format,
    images: &Images<'_>,
) -> Rendered {
    let ctx = PageContext::in_layout(layout, entries, page, format, images);
    let text = match format {
        Format::Markdown => markdown_file(page, body, &ctx),
        Format::Html => html_file(&page.title, &page.icon, body, &ctx),
    };
    ctx.finish(text)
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
    let mut bundle = Bundle::default();
    for page in layout.pages() {
        let body = blocks::read_page(&store.load(&page.id)?);
        let rendered = render_in_layout(&layout, &map, page, &body, format, &images);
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
        created_at: entry.map_or(0, |e| e.created_at),
        dir: Vec::new(),
        stem: String::new(),
        wiki: String::new(),
        children: Vec::new(),
    });
    page.stem = sanitize(&page.title);
    page.dir = Vec::new();
    let body = blocks::read_page(&store.load(page_id)?);
    let images = Images::new(attachments);
    let image: Box<dyn Fn(&str) -> String> = match format {
        Format::Markdown => Box::new(|id| encode_path(&images.path(id))),
        Format::Html => Box::new(|id| data_uri(attachments, id)),
    };
    let ctx = PageContext::new(&layout, &map, Vec::new(), format.ext(), image);
    let text = match format {
        Format::Markdown => markdown_file(&page, &body, &ctx),
        Format::Html => html_file(&page.title, &page.icon, &body, &ctx),
    };
    let rendered = ctx.finish(text);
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
