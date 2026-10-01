use std::path::PathBuf;

use folio_core::blocks::{self, PageBody};
use folio_core::markdown::parse::{Resolver, parse};
use folio_core::markdown::{LinkContext, LinkedPage, to_markdown};
use yrs::updates::decoder::Decode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

struct Ctx;

impl LinkContext for Ctx {
    fn page(&self, id: &str) -> Option<LinkedPage> {
        let (title, wiki) = match id {
            "p-guide" => ("Trail guide", "Trail guide"),
            "p-stove" => ("Stove", "Gear/Stove"),
            _ => return None,
        };
        Some(LinkedPage {
            title: title.into(),
            wiki: wiki.into(),
            href: None,
        })
    }

    fn image_src(&self, attachment: &str) -> String {
        format!("_attachments/{attachment}.png")
    }
}

struct Res;

impl Resolver for Res {
    fn page(&mut self, target: &str) -> Option<String> {
        match target {
            "Trail guide" => Some("p-guide".into()),
            "Gear/Stove" => Some("p-stove".into()),
            _ => None,
        }
    }

    fn image(&mut self, target: &str) -> Option<String> {
        target
            .strip_prefix("_attachments/")?
            .strip_suffix(".png")
            .map(str::to_owned)
    }
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures")
}

fn editor_fixture() -> Doc {
    let doc = Doc::new();
    let bytes = std::fs::read(fixtures().join("page.ydoc")).unwrap();
    doc.transact_mut()
        .apply_update(Update::decode_v1(&bytes).unwrap())
        .unwrap();
    doc
}

#[test]
fn the_editor_fixture_serializes_to_the_golden_markdown() {
    let body = blocks::read_page(&editor_fixture());
    let markdown = to_markdown(&body.blocks, &Ctx);
    let golden = fixtures().join("page.md");
    if std::env::var_os("UPDATE_FIXTURES").is_some() || !golden.exists() {
        std::fs::write(&golden, &markdown).unwrap();
    }
    assert_eq!(markdown, std::fs::read_to_string(golden).unwrap());
}

#[test]
fn the_golden_markdown_imports_back_to_the_same_page() {
    let original = blocks::read_page(&editor_fixture());
    let markdown = std::fs::read_to_string(fixtures().join("page.md")).unwrap();
    let imported = parse(&markdown, &mut Res);
    assert_eq!(imported, original.blocks);

    let doc = Doc::new();
    blocks::write_page(
        &doc,
        &PageBody {
            blocks: imported,
            props: Default::default(),
        },
    );
    let path = fixtures().join("page.imported.ydoc");
    if std::env::var_os("UPDATE_FIXTURES").is_some() || !path.exists() {
        let bytes = doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        std::fs::write(&path, bytes).unwrap();
    }
    let checked_in = Doc::new();
    checked_in
        .transact_mut()
        .apply_update(Update::decode_v1(&std::fs::read(path).unwrap()).unwrap())
        .unwrap();
    assert_eq!(blocks::read_page(&checked_in), blocks::read_page(&doc));
}
