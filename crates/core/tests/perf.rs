use std::time::{Duration, Instant};

use folio_core::{DocHub, DocStore};
use yrs::{
    Any, Map, MapPrelim, ReadTxn, StateVector, Transact, XmlElementPrelim, XmlFragment,
    XmlTextPrelim,
};

const PAGES: usize = 10_000;
const META: &str = "0199a0c4-0000-7000-8000-00000000meta";

fn page_id(i: usize) -> String {
    format!("0199a0c4-0000-7000-8000-{i:012}")
}

fn meta_update() -> Vec<u8> {
    let doc = yrs::Doc::new();
    let pages = doc.get_or_insert_map("pages");
    let mut txn = doc.transact_mut();
    for i in 0..PAGES {
        let parent = if i < 100 {
            Any::Null
        } else {
            Any::from(page_id(i % 100))
        };
        pages.insert(
            &mut txn,
            page_id(i),
            MapPrelim::from([
                ("title".to_owned(), Any::from(format!("Page number {i}"))),
                ("icon".to_owned(), Any::from("")),
                ("parentId".to_owned(), parent),
                ("order".to_owned(), Any::from(format!("a{i:05}"))),
                ("kind".to_owned(), Any::from("page")),
                (
                    "createdAt".to_owned(),
                    Any::from(1_700_000_000_000.0 + i as f64),
                ),
                ("trashedAt".to_owned(), Any::Null),
            ]),
        );
    }
    txn.encode_state_as_update_v1(&StateVector::default())
}

fn page_update(i: usize) -> Vec<u8> {
    let doc = yrs::Doc::new();
    let root = doc.get_or_insert_xml_fragment("content");
    let mut txn = doc.transact_mut();
    for p in 0..5 {
        let para = root.push_back(&mut txn, XmlElementPrelim::empty("paragraph"));
        para.push_back(
            &mut txn,
            XmlTextPrelim::new(format!(
                "Paragraph {p} of page {i} with some words about #topic{} and other things",
                i % 50
            )),
        );
    }
    txn.encode_state_as_update_v1(&StateVector::default())
}

fn build(path: &std::path::Path) {
    let mut hub = DocHub::new(DocStore::open(path).unwrap());
    hub.apply_update(META, &meta_update(), None).unwrap();
    for i in 0..PAGES {
        hub.apply_update(&page_id(i), &page_update(i), None)
            .unwrap();
    }
    let run = hub.compact_all();
    assert!(run.errors.is_empty());
    let run = hub.index_pending();
    assert!(run.errors.is_empty());
}

fn timed<T>(label: &str, f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let out = f();
    let took = start.elapsed();
    eprintln!("{label}: {took:?}");
    (out, took)
}

#[test]
#[ignore = "slow; run with: cargo test --release -p folio-core --test perf -- --ignored"]
fn a_10k_page_workspace_opens_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("folio.db");
    timed("build", || build(&path));

    let (mut store, open) = timed("open", || DocStore::open(&path).unwrap());
    let (state, meta) = timed("meta state", || store.encode_state(META).unwrap());
    eprintln!("meta doc: {} KB", state.len() / 1024);
    let budget = Duration::from_millis(400);
    assert!(open + meta < budget, "opening took {:?}", open + meta);

    timed("quick_check", || {
        let conn = rusqlite::Connection::open(&path).unwrap();
        let ok: String = conn
            .query_row("PRAGMA quick_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ok, "ok");
    });
    eprintln!(
        "file: {} MB",
        std::fs::metadata(&path).unwrap().len() / 1_000_000
    );
    timed("reindex meta", || {
        store.index_docs(&[META.to_owned()], None).unwrap()
    });
    timed("state vectors of every doc", || {
        for i in 0..PAGES {
            store.state_vector(&page_id(i)).unwrap();
        }
    });
}
