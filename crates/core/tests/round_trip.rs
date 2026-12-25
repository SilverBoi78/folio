use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use folio_core::blocks::{self, Block, Inline};
use folio_core::export::{self, Format};
use folio_core::extract::page_entries;
use folio_core::import::{self, ImportReport};
use folio_core::{AttachmentStore, DocHub, DocStore};
use yrs::Any;

struct Workspace {
    hub: Mutex<DocHub>,
    attachments: AttachmentStore,
    id: String,
    _dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = DocStore::open_in_memory().unwrap();
        let id = store.local_workspace_id().unwrap();
        Self {
            hub: Mutex::new(DocHub::new(store)),
            attachments: AttachmentStore::open(dir.path().join("attachments")).unwrap(),
            id,
            _dir: dir,
        }
    }

    fn import(&mut self, dir: &Path, wrap: Option<&str>) -> ImportReport {
        import::import_folder(&self.hub, &self.attachments, &self.id, dir, wrap).unwrap()
    }

    fn export(&self, format: Format) -> export::Bundle {
        export::workspace(
            self.hub.lock().unwrap().store(),
            &self.attachments,
            &self.id,
            "My Notes",
            format,
        )
        .unwrap()
    }

    fn titles(&self) -> BTreeMap<String, String> {
        let meta = self.hub.lock().unwrap().store().load(&self.id).unwrap();
        page_entries(&meta)
            .unwrap_or_default()
            .into_iter()
            .map(|e| (e.title, e.id))
            .collect()
    }

    fn body(&self, id: &str) -> blocks::PageBody {
        blocks::read_page(&self.hub.lock().unwrap().store().load(id).unwrap())
    }
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name)
}

fn files_in(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

#[test]
fn a_folio_vault_survives_import_and_export_unchanged() {
    let vault = fixture("vault");
    let mut ws = Workspace::new();
    let report = ws.import(&vault, None);
    assert_eq!(report.pages, 8, "{report:?}");
    assert_eq!(report.images, 1);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let meta = ws.hub.lock().unwrap().store().load(&ws.id).unwrap();
    let templates: Vec<String> = page_entries(&meta)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.kind == "template")
        .map(|e| e.id)
        .collect();
    assert_eq!(templates, ["0199a0c4-0000-7000-8000-000000000006"]);

    let out = tempfile::tempdir().unwrap();
    let bundle = ws.export(Format::Markdown);
    export::write_bundle(&bundle, &ws.attachments, out.path()).unwrap();

    let expected = files_in(&vault);
    let actual = files_in(out.path());
    assert_eq!(
        actual.keys().collect::<Vec<_>>(),
        expected.keys().collect::<Vec<_>>()
    );
    for (path, bytes) in &expected {
        assert_eq!(
            String::from_utf8_lossy(&actual[path]),
            String::from_utf8_lossy(bytes),
            "{path} changed in the round trip"
        );
    }
}

#[test]
fn an_obsidian_vault_imports_with_links_images_and_properties() {
    let mut ws = Workspace::new();
    let report = ws.import(&fixture("obsidian"), Some("obsidian"));
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert_eq!(
        report.images, 1,
        "the map is shared by two notes but stored once"
    );

    let titles = ws.titles();
    assert_eq!(
        titles.keys().collect::<Vec<_>>(),
        ["Home", "Packing", "Travel", "Trip ideas", "obsidian"],
        "Travel has no note of its own, so a page is made for the folder"
    );
    let meta = ws.hub.lock().unwrap().store().load(&ws.id).unwrap();
    let entries = page_entries(&meta).unwrap();
    let parent_title = |title: &str| {
        let entry = entries.iter().find(|e| e.title == title).unwrap();
        let parent = entry.parent_id.as_deref()?;
        entries
            .iter()
            .find(|e| e.id == parent)
            .map(|e| e.title.clone())
    };
    assert_eq!(parent_title("Home").as_deref(), Some("obsidian"));
    assert_eq!(parent_title("Trip ideas").as_deref(), Some("Travel"));
    assert_eq!(parent_title("obsidian"), None);
    let packing: Vec<_> = entries.iter().filter(|e| e.title == "Packing").collect();
    assert_eq!(packing.len(), 2);
    let travel_id = &titles["Travel"];
    let travel_packing = packing
        .iter()
        .find(|e| e.parent_id.as_ref() == Some(travel_id))
        .unwrap();
    let root_packing = packing
        .iter()
        .find(|e| e.parent_id.as_ref() != Some(travel_id))
        .unwrap();

    let home = ws.body(&titles["Home"]);
    assert_eq!(
        home.props.get("aliases"),
        Some(&Any::Array(vec![Any::from("Start page")].into()))
    );
    assert_eq!(
        home.props.get("tags"),
        Some(&Any::Array(vec![Any::from("start")].into()))
    );
    let Block::BulletList(items) = &home.blocks[1] else {
        panic!("{:?}", home.blocks[1]);
    };
    assert_eq!(
        items[0][0],
        Block::Paragraph(vec![
            Inline::text("Plan the "),
            Inline::PageLink(titles["Trip ideas"].clone())
        ])
    );
    assert_eq!(
        items[1][0],
        Block::Paragraph(vec![
            Inline::text("Check "),
            Inline::PageLink(root_packing.id.clone())
        ])
    );
    assert!(matches!(&home.blocks[3], Block::Image(id, _) if id.len() == 64));
    assert!(matches!(&home.blocks[4], Block::Callout(icon, _) if icon == "📌"));
    assert!(matches!(&home.blocks[6], Block::Heading(3, _)));
    assert_eq!(
        home.blocks[7],
        Block::Paragraph(vec![Inline::text(
            "A link to [[Missing note]] stays as text."
        )])
    );

    let trip = ws.body(&titles["Trip ideas"]);
    assert_eq!(
        trip.blocks[0],
        Block::Paragraph(vec![
            Inline::text("Back to the "),
            Inline::PageLink(titles["Home"].clone()),
            Inline::text(". See also "),
            Inline::PageLink(travel_packing.id.clone()),
            Inline::text(" and "),
            Inline::PageLink(root_packing.id.clone()),
            Inline::text("."),
        ]),
        "[[Packing]] picks the note in the same folder; the relative link picks the root one"
    );
}

#[test]
fn exporting_an_imported_export_changes_nothing() {
    let mut first = Workspace::new();
    first.import(&fixture("obsidian"), Some("obsidian"));
    let exported = tempfile::tempdir().unwrap();
    export::write_bundle(
        &first.export(Format::Markdown),
        &first.attachments,
        exported.path(),
    )
    .unwrap();

    let mut second = Workspace::new();
    let report = second.import(exported.path(), None);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let again = tempfile::tempdir().unwrap();
    export::write_bundle(
        &second.export(Format::Markdown),
        &second.attachments,
        again.path(),
    )
    .unwrap();

    let a = files_in(exported.path());
    let b = files_in(again.path());
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    for (path, bytes) in &a {
        assert_eq!(
            String::from_utf8_lossy(&b[path]),
            String::from_utf8_lossy(bytes),
            "{path}"
        );
    }
}

#[test]
fn importing_twice_never_reuses_ids() {
    let mut ws = Workspace::new();
    ws.import(&fixture("vault"), None);
    let report = ws.import(&fixture("vault"), Some("vault"));
    assert_eq!(report.pages, 9);
    let meta = ws.hub.lock().unwrap().store().load(&ws.id).unwrap();
    let entries = page_entries(&meta).unwrap();
    assert_eq!(entries.len(), 17);
    let welcomes: Vec<_> = entries.iter().filter(|e| e.title == "Welcome").collect();
    assert_eq!(welcomes.len(), 2);
    assert_ne!(welcomes[0].id, welcomes[1].id);
    for entry in &entries {
        assert!(
            folio_core::order_key::is_valid(&entry.order),
            "{}",
            entry.order
        );
    }
}

#[test]
fn html_export_links_pages_and_lists_them_in_an_index() {
    let mut ws = Workspace::new();
    ws.import(&fixture("vault"), None);
    let bundle = ws.export(Format::Html);
    let files: BTreeMap<&str, &str> = bundle
        .files
        .iter()
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    let welcome = files["Welcome.html"];
    assert!(
        welcome.contains("<h1 class=\"title\">👋 Welcome</h1>"),
        "{welcome}"
    );
    assert!(
        welcome.contains("<a class=\"page-link\" href=\"Recipes/Notes.html\">Notes</a>"),
        "{welcome}"
    );
    let alpha = files["Projects/Alpha.html"];
    assert!(alpha.contains("href=\"Notes.html\""), "{alpha}");
    let pancakes = files["Recipes/Pancakes.html"];
    assert!(pancakes.contains("src=\"../_attachments/ed640b53119983a5a5bc3a9c9135099a382fd224183d974ec527f22356ff3188.png\""));
    let index = files["index.html"];
    assert!(
        index.contains("<a href=\"Projects/Alpha.html\">Alpha</a>"),
        "{index}"
    );
    assert!(
        index.contains("<a href=\"What-%20now.html\">What: now?</a>"),
        "{index}"
    );
}

#[test]
fn single_pages_export_with_their_images() {
    let mut ws = Workspace::new();
    ws.import(&fixture("vault"), None);
    let titles = ws.titles();
    let id = &titles["Pancakes"];

    let md = export::single_page(
        ws.hub.lock().unwrap().store(),
        &ws.attachments,
        &ws.id,
        id,
        Format::Markdown,
    )
    .unwrap();
    assert_eq!(md.file_name, "Pancakes.md");
    assert!(
        md.text.contains("![batter](_attachments/ed640b"),
        "{}",
        md.text
    );
    let dir = tempfile::tempdir().unwrap();
    let summary =
        export::write_single(&md, &ws.attachments, &dir.path().join("Pancakes.md")).unwrap();
    assert_eq!(summary.images, 1);
    assert!(
        dir.path()
            .join("_attachments")
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );

    let html = export::single_page(
        ws.hub.lock().unwrap().store(),
        &ws.attachments,
        &ws.id,
        id,
        Format::Html,
    )
    .unwrap();
    assert_eq!(html.file_name, "Pancakes.html");
    assert!(
        html.text.contains("src=\"data:image/png;base64,iVBOR"),
        "{}",
        html.text
    );
    assert!(html.images.is_empty());

    let (title, text) =
        export::page_text(ws.hub.lock().unwrap().store(), &ws.attachments, &ws.id, id).unwrap();
    assert_eq!(title, "Pancakes");
    assert!(text.starts_with("Pancakes\n\n"), "{text}");
    assert!(!text.contains("_attachments"), "{text}");
    assert!(!text.contains("created:"), "{text}");
}

#[test]
fn files_picked_in_a_browser_import_like_a_folder() {
    for name in ["vault", "obsidian"] {
        let dir = fixture(name);
        let mut from_disk = Workspace::new();
        let expected = from_disk.import(&dir, Some("Notes"));

        let mut picked = import::Uploaded::default();
        for (path, bytes) in files_in(&dir) {
            picked.insert(&path, bytes, Some(1_790_000_000_000));
        }
        picked.insert(".obsidian/app.json", b"{}".to_vec(), None);
        picked.insert("../outside.md", b"no".to_vec(), None);
        let ws = Workspace::new();
        let report =
            import::import_from(&ws.hub, &ws.attachments, &ws.id, &picked, Some("Notes")).unwrap();
        assert_eq!(report.pages, expected.pages, "{name}");
        assert_eq!(report.images, expected.images, "{name}");
        assert_eq!(report.skipped, expected.skipped, "{name}");
        assert_eq!(
            ws.titles().keys().collect::<Vec<_>>(),
            from_disk.titles().keys().collect::<Vec<_>>()
        );

        let bundle = ws.export(Format::Markdown);
        let (zip, images) =
            export::zip_bundle(&bundle.files, &bundle.images, &ws.attachments).unwrap();
        assert_eq!(images, report.images);
        assert!(zip.starts_with(b"PK"));
    }
}
