use std::collections::{BTreeMap, HashMap};

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use yrs::Doc;

use crate::Result;
use crate::extract::{self, LINK_CLOSE, LINK_OPEN, PageContent, PageEntry};
use crate::store::{execute, query_one};

const HIT_OPEN: char = '\u{1}';
const HIT_CLOSE: char = '\u{2}';
const CONTEXT_BEFORE: usize = 80;
const CONTEXT_AFTER: usize = 140;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Segment {
    Text(String),
    Hit(String),
    Link(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub page_id: String,
    pub snippet: Vec<Segment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backlink {
    pub page_id: String,
    pub contexts: Vec<Vec<Segment>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskEntry {
    pub page_id: String,
    pub position: u32,
    pub text: Vec<Segment>,
    pub checked: bool,
    pub due: Option<String>,
}

pub(crate) fn index_doc(conn: &Connection, doc_id: &str, doc: &Doc) -> Result<()> {
    if let Some(entries) = extract::page_entries(doc) {
        index_workspace(conn, doc_id, &entries)?;
    }
    let content = extract::page_content(doc);
    let props = extract::page_props(doc);
    if content.is_some() || props.is_some() {
        index_page(
            conn,
            doc_id,
            &content.unwrap_or_default(),
            &props.unwrap_or_default(),
        )?;
    }
    execute(conn, "DELETE FROM index_queue WHERE doc_id = ?1", [doc_id])?;
    Ok(())
}

pub(crate) fn remove_doc(conn: &Connection, doc_id: &str) -> Result<()> {
    remove_page(conn, doc_id)?;
    execute(
        conn,
        "UPDATE pages_idx SET listed = 0, workspace_id = NULL WHERE workspace_id = ?1",
        [doc_id],
    )?;
    execute(conn, "DELETE FROM index_queue WHERE doc_id = ?1", [doc_id])?;
    Ok(())
}

pub(crate) fn enqueue(conn: &Connection, doc_id: &str) -> Result<()> {
    execute(
        conn,
        "INSERT INTO index_queue (doc_id) VALUES (?1) ON CONFLICT DO NOTHING",
        [doc_id],
    )?;
    Ok(())
}

pub(crate) fn queued(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached("SELECT doc_id FROM index_queue ORDER BY doc_id")?;
    let ids = stmt
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

pub(crate) fn reset(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "DELETE FROM pages_idx;
         DELETE FROM fts;
         DELETE FROM links;
         DELETE FROM tags;
         DELETE FROM tasks;
         DELETE FROM props_idx;
         INSERT OR IGNORE INTO index_queue (doc_id)
             SELECT id FROM docs UNION SELECT doc_id FROM doc_updates;",
    )?;
    Ok(())
}

struct Row {
    rid: i64,
    title: String,
    icon: String,
    parent_id: Option<String>,
    ord: String,
    kind: String,
    created_at: i64,
    trashed: bool,
    listed: bool,
}

fn index_workspace(conn: &Connection, workspace_id: &str, entries: &[PageEntry]) -> Result<()> {
    let mut existing: HashMap<String, Row> = HashMap::new();
    {
        let mut stmt = conn.prepare_cached(
            "SELECT id, rid, title, icon, parent_id, ord, kind, created_at, trashed, listed
             FROM pages_idx WHERE workspace_id = ?1",
        )?;
        let rows = stmt.query_map([workspace_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Row {
                    rid: row.get(1)?,
                    title: row.get(2)?,
                    icon: row.get(3)?,
                    parent_id: row.get(4)?,
                    ord: row.get(5)?,
                    kind: row.get(6)?,
                    created_at: row.get(7)?,
                    trashed: row.get(8)?,
                    listed: row.get(9)?,
                },
            ))
        })?;
        for row in rows {
            let (id, row) = row?;
            existing.insert(id, row);
        }
    }

    let trashed = extract::trashed_ids(entries);
    for entry in entries {
        let is_trashed = trashed.contains(entry.id.as_str());
        let (rid, old_title) = match existing.remove(&entry.id) {
            Some(row) => {
                let unchanged = row.listed
                    && row.title == entry.title
                    && row.icon == entry.icon
                    && row.parent_id == entry.parent_id
                    && row.ord == entry.order
                    && row.kind == entry.kind
                    && row.created_at == entry.created_at
                    && row.trashed == is_trashed;
                if unchanged {
                    continue;
                }
                (row.rid, Some(row.title))
            }
            None => {
                let rid = ensure_row(conn, &entry.id)?;
                let title: String = query_one(
                    conn,
                    "SELECT title FROM pages_idx WHERE rid = ?1",
                    [rid],
                    |r| r.get(0),
                )?;
                (rid, Some(title))
            }
        };
        execute(
            conn,
            "UPDATE pages_idx SET workspace_id = ?2, title = ?3, icon = ?4, parent_id = ?5,
                 kind = ?6, created_at = ?7, trashed = ?8, ord = ?9, listed = 1
             WHERE rid = ?1",
            params![
                rid,
                workspace_id,
                entry.title,
                entry.icon,
                entry.parent_id,
                entry.kind,
                entry.created_at,
                is_trashed,
                entry.order
            ],
        )?;
        if old_title.as_deref() != Some(entry.title.as_str()) {
            execute(
                conn,
                "UPDATE fts SET title = ?2 WHERE rowid = ?1",
                params![rid, entry.title],
            )?;
        }
    }

    for id in existing.keys() {
        remove_page(conn, id)?;
    }
    Ok(())
}

fn index_page(
    conn: &Connection,
    page_id: &str,
    content: &PageContent,
    props: &BTreeMap<String, serde_json::Value>,
) -> Result<()> {
    let rid = ensure_row(conn, page_id)?;
    let body = content.body.replace([HIT_OPEN, HIT_CLOSE], " ");
    execute(
        conn,
        "UPDATE fts SET body = ?2 WHERE rowid = ?1",
        params![rid, body],
    )?;
    execute(
        conn,
        "UPDATE pages_idx SET edited_at = COALESCE((
             SELECT MAX(t) FROM (
                 SELECT MAX(created_at) AS t FROM doc_updates WHERE doc_id = ?2
                 UNION ALL SELECT updated_at FROM docs WHERE id = ?2)), 0)
         WHERE rid = ?1",
        params![rid, page_id],
    )?;

    execute(conn, "DELETE FROM props_idx WHERE page_id = ?1", [page_id])?;
    let mut insert =
        conn.prepare_cached("INSERT INTO props_idx (page_id, key, value) VALUES (?1, ?2, ?3)")?;
    for (key, value) in props {
        if !value.is_null() {
            insert.execute(params![page_id, key, value.to_string()])?;
        }
    }

    execute(conn, "DELETE FROM links WHERE source_id = ?1", [page_id])?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO links (source_id, position, target_id, context) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (i, link) in content.links.iter().enumerate() {
        insert.execute(params![page_id, i as i64, link.target, link.context])?;
    }

    execute(conn, "DELETE FROM tags WHERE page_id = ?1", [page_id])?;
    let mut insert = conn.prepare_cached("INSERT INTO tags (page_id, name) VALUES (?1, ?2)")?;
    for tag in &content.tags {
        insert.execute(params![page_id, tag])?;
    }

    execute(conn, "DELETE FROM tasks WHERE page_id = ?1", [page_id])?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO tasks (page_id, position, text, checked, due) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (i, task) in content.tasks.iter().enumerate() {
        insert.execute(params![
            page_id,
            i as i64,
            task.text,
            task.checked,
            task.due
        ])?;
    }
    Ok(())
}

fn ensure_row(conn: &Connection, id: &str) -> Result<i64> {
    let inserted = execute(
        conn,
        "INSERT INTO pages_idx (id) VALUES (?1) ON CONFLICT (id) DO NOTHING",
        [id],
    )?;
    if inserted == 1 {
        let rid = conn.last_insert_rowid();
        execute(
            conn,
            "INSERT INTO fts (rowid, title, body) VALUES (?1, '', '')",
            [rid],
        )?;
        return Ok(rid);
    }
    Ok(query_one(
        conn,
        "SELECT rid FROM pages_idx WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?)
}

fn remove_page(conn: &Connection, page_id: &str) -> Result<()> {
    let rid: Option<i64> = query_one(
        conn,
        "SELECT rid FROM pages_idx WHERE id = ?1",
        [page_id],
        |r| r.get(0),
    )
    .optional()?;
    if let Some(rid) = rid {
        execute(conn, "DELETE FROM fts WHERE rowid = ?1", [rid])?;
        execute(conn, "DELETE FROM pages_idx WHERE rid = ?1", [rid])?;
    }
    execute(conn, "DELETE FROM links WHERE source_id = ?1", [page_id])?;
    execute(conn, "DELETE FROM tags WHERE page_id = ?1", [page_id])?;
    execute(conn, "DELETE FROM tasks WHERE page_id = ?1", [page_id])?;
    execute(conn, "DELETE FROM props_idx WHERE page_id = ?1", [page_id])?;
    Ok(())
}

pub(crate) fn search(conn: &Connection, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
    let Some(expr) = match_expression(query) else {
        return Ok(Vec::new());
    };
    let mut stmt = conn.prepare_cached(
        "SELECT p.id, snippet(fts, 1, ?2, ?3, '…', 16)
         FROM fts JOIN pages_idx p ON p.rid = fts.rowid
         WHERE fts MATCH ?1 AND p.listed = 1 AND p.trashed = 0
         ORDER BY bm25(fts, 8.0, 1.0), p.rid
         LIMIT ?4",
    )?;
    let hits = stmt
        .query_map(
            params![
                expr,
                HIT_OPEN.to_string(),
                HIT_CLOSE.to_string(),
                limit as i64
            ],
            |row| {
                Ok(SearchHit {
                    page_id: row.get(0)?,
                    snippet: snippet_segments(&row.get::<_, String>(1)?),
                })
            },
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(hits)
}

pub fn match_expression(query: &str) -> Option<String> {
    let terms: Vec<String> = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.to_lowercase()))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

fn snippet_segments(snippet: &str) -> Vec<Segment> {
    let flat = snippet.replace('\n', " ");
    let mut segments = Vec::new();
    for (i, part) in flat.split(HIT_OPEN).enumerate() {
        let (hit, rest) = match part.split_once(HIT_CLOSE) {
            Some((hit, rest)) if i > 0 => (Some(hit), rest),
            _ => (None, part),
        };
        if let Some(hit) = hit.filter(|h| !h.is_empty()) {
            segments.push(Segment::Hit(hit.to_owned()));
        }
        if !rest.is_empty() {
            segments.push(Segment::Text(rest.to_owned()));
        }
    }
    segments
}

pub(crate) fn backlinks(conn: &Connection, page_id: &str) -> Result<Vec<Backlink>> {
    let mut stmt = conn.prepare_cached(
        "SELECT l.source_id, l.context
         FROM links l JOIN pages_idx p ON p.id = l.source_id
         WHERE l.target_id = ?1 AND l.source_id <> ?1 AND p.listed = 1 AND p.trashed = 0
         ORDER BY p.title COLLATE NOCASE, l.source_id, l.position",
    )?;
    let rows = stmt.query_map([page_id], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut backlinks: Vec<Backlink> = Vec::new();
    for row in rows {
        let (source, context) = row?;
        let segments = context_segments(&context, page_id);
        match backlinks.last_mut() {
            Some(last) if last.page_id == source => {
                if !last.contexts.contains(&segments) {
                    last.contexts.push(segments);
                }
            }
            _ => backlinks.push(Backlink {
                page_id: source,
                contexts: vec![segments],
            }),
        }
    }
    Ok(backlinks)
}

pub fn context_segments(context: &str, target: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut rest = context;
    while let Some(open) = rest.find(LINK_OPEN) {
        if open > 0 {
            segments.push(Segment::Text(rest[..open].to_owned()));
        }
        let after = &rest[open + LINK_OPEN.len_utf8()..];
        let Some(close) = after.find(LINK_CLOSE) else {
            rest = after;
            break;
        };
        segments.push(Segment::Link(after[..close].to_owned()));
        rest = &after[close + LINK_CLOSE.len_utf8()..];
    }
    if !rest.is_empty() {
        segments.push(Segment::Text(rest.to_owned()));
    }

    let Some(at) = segments
        .iter()
        .position(|s| matches!(s, Segment::Link(id) if id == target))
    else {
        return segments;
    };
    let mut before = trim_before(&segments[..at], CONTEXT_BEFORE);
    let after = trim_after(&segments[at + 1..], CONTEXT_AFTER);
    before.push(segments[at].clone());
    before.extend(after);
    before
}

fn trim_before(segments: &[Segment], budget: usize) -> Vec<Segment> {
    let mut kept = Vec::new();
    let mut used = 0;
    for segment in segments.iter().rev() {
        let Segment::Text(text) = segment else {
            kept.push(segment.clone());
            continue;
        };
        let len = text.chars().count();
        if used + len <= budget {
            used += len;
            kept.push(segment.clone());
            continue;
        }
        let skip = len - (budget - used);
        let tail: String = text.chars().skip(skip).collect();
        let tail = match tail.find(char::is_whitespace) {
            Some(space) if space + 1 < tail.len() => tail[space..].trim_start().to_owned(),
            _ => tail,
        };
        kept.push(Segment::Text(format!("…{tail}")));
        break;
    }
    kept.reverse();
    kept
}

fn trim_after(segments: &[Segment], budget: usize) -> Vec<Segment> {
    let mut kept = Vec::new();
    let mut used = 0;
    for segment in segments {
        let Segment::Text(text) = segment else {
            kept.push(segment.clone());
            continue;
        };
        let len = text.chars().count();
        if used + len <= budget {
            used += len;
            kept.push(segment.clone());
            continue;
        }
        let head: String = text.chars().take(budget - used).collect();
        let head = match head.rfind(char::is_whitespace) {
            Some(space) if space > 0 => head[..space].trim_end().to_owned(),
            _ => head,
        };
        kept.push(Segment::Text(format!("{head}…")));
        break;
    }
    kept
}

pub(crate) fn tags(conn: &Connection) -> Result<Vec<TagCount>> {
    let mut stmt = conn.prepare_cached(
        "SELECT t.name, COUNT(*)
         FROM tags t JOIN pages_idx p ON p.id = t.page_id
         WHERE p.listed = 1 AND p.trashed = 0
         GROUP BY t.name ORDER BY t.name",
    )?;
    let tags = stmt
        .query_map([], |row| {
            Ok(TagCount {
                name: row.get(0)?,
                count: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(tags)
}

pub(crate) fn pages_with_tag(conn: &Connection, tag: &str) -> Result<Vec<String>> {
    let mut stmt = conn.prepare_cached(
        "SELECT p.id
         FROM tags t JOIN pages_idx p ON p.id = t.page_id
         WHERE t.name = ?1 AND p.listed = 1 AND p.trashed = 0
         ORDER BY p.title COLLATE NOCASE, p.id",
    )?;
    let ids = stmt
        .query_map([tag.trim_start_matches('#').to_lowercase()], |row| {
            row.get(0)
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

pub(crate) fn tasks(conn: &Connection) -> Result<Vec<TaskEntry>> {
    let mut stmt = conn.prepare_cached(
        "WITH RECURSIVE templates(id) AS (
             SELECT id FROM pages_idx WHERE kind = 'template'
             UNION SELECT p.id FROM pages_idx p JOIN templates t ON p.parent_id = t.id)
         SELECT t.page_id, t.position, t.text, t.checked, t.due
         FROM tasks t JOIN pages_idx p ON p.id = t.page_id
         WHERE p.listed = 1 AND p.trashed = 0
             AND (t.text <> '' OR t.due IS NOT NULL)
             AND t.page_id NOT IN templates
         ORDER BY t.page_id, t.position",
    )?;
    let tasks = stmt
        .query_map([], |row| {
            Ok(TaskEntry {
                page_id: row.get(0)?,
                position: row.get(1)?,
                text: context_segments(&row.get::<_, String>(2)?, ""),
                checked: row.get(3)?,
                due: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(tasks)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use web_time::Instant;

    use yrs::{Doc, ReadTxn, StateVector, Transact, XmlFragment};

    use super::*;
    use crate::extract::testdocs::*;
    use crate::hub::WORK_BUDGET;
    use crate::{DocHub, DocStore};

    const WS: &str = "ws";

    fn put(store: &mut DocStore, id: &str, doc: &Doc) {
        let update = doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        store.apply_update(id, &update).unwrap();
        assert!(
            store
                .index_docs(&[id.to_owned()], None)
                .unwrap()
                .errors
                .is_empty()
        );
    }

    fn put_diff(store: &mut DocStore, id: &str, doc: &Doc, change: impl FnOnce(&Doc)) {
        let before = doc.transact().state_vector();
        change(doc);
        let update = doc.transact().encode_state_as_update_v1(&before);
        store.apply_update(id, &update).unwrap();
        assert!(
            store
                .index_docs(&[id.to_owned()], None)
                .unwrap()
                .errors
                .is_empty()
        );
    }

    fn ids(hits: &[SearchHit]) -> Vec<&str> {
        hits.iter().map(|h| h.page_id.as_str()).collect()
    }

    fn text_of(segments: &[Segment]) -> String {
        segments
            .iter()
            .map(|s| match s {
                Segment::Text(t) | Segment::Hit(t) => t.clone(),
                Segment::Link(id) => format!("[[{id}]]"),
            })
            .collect()
    }

    #[test]
    fn links_survive_renames_and_moves() {
        let mut store = DocStore::open_in_memory().unwrap();
        let meta = meta_doc(&[
            entry("a", "Alpha"),
            entry("b", "Setup Guide"),
            entry("c", "Projects"),
        ]);
        put(&mut store, WS, &meta);
        put(
            &mut store,
            "a",
            &page_doc(&[Block::Paragraph(vec![
                Inline::Text("Finish the "),
                Inline::Link("b"),
                Inline::Text(" with Jordan."),
            ])]),
        );
        let before = store.backlinks("b").unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].page_id, "a");
        assert_eq!(
            before[0].contexts,
            vec![vec![
                Segment::Text("Finish the ".into()),
                Segment::Link("b".into()),
                Segment::Text(" with Jordan.".into()),
            ]]
        );

        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(
                doc,
                &[Entry {
                    id: "b",
                    title: "Server Setup",
                    parent: Some("c"),
                    trashed: false,
                }],
            )
        });
        assert_eq!(store.backlinks("b").unwrap(), before);
        assert_eq!(ids(&store.search("server", 10).unwrap()), ["b"]);
        assert!(store.search("guide", 10).unwrap().is_empty());

        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(doc, &[entry("a", "Alpha renamed")]);
            set_entries(
                doc,
                &[Entry {
                    id: "a",
                    title: "Alpha renamed",
                    parent: Some("c"),
                    trashed: false,
                }],
            );
        });
        assert_eq!(store.backlinks("b").unwrap(), before);
    }

    #[test]
    fn backlinks_skip_trashed_sources_and_self_links() {
        let mut store = DocStore::open_in_memory().unwrap();
        let meta = meta_doc(&[entry("a", "A"), entry("b", "B"), entry("t", "T")]);
        put(&mut store, WS, &meta);
        for source in ["a", "b", "t"] {
            put(
                &mut store,
                source,
                &page_doc(&[Block::Paragraph(vec![
                    Inline::Text("to "),
                    Inline::Link("t"),
                ])]),
            );
        }
        let sources = |store: &DocStore| -> Vec<String> {
            store
                .backlinks("t")
                .unwrap()
                .into_iter()
                .map(|b| b.page_id)
                .collect()
        };
        assert_eq!(sources(&store), ["a", "b"]);

        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(
                doc,
                &[Entry {
                    id: "a",
                    title: "A",
                    parent: None,
                    trashed: true,
                }],
            )
        });
        assert_eq!(sources(&store), ["b"]);
    }

    #[test]
    fn search_ranks_titles_and_highlights_body_matches() {
        let mut store = DocStore::open_in_memory().unwrap();
        let meta = meta_doc(&[
            entry("1", "Backup plan"),
            entry("2", "Camping trip"),
            entry("3", "Recipes"),
        ]);
        put(&mut store, WS, &meta);
        put(
            &mut store,
            "1",
            &page_doc(&[text("Nightly copies of the server.")]),
        );
        put(
            &mut store,
            "2",
            &page_doc(&[text("Bring the backpacking stove and two fuel cans.")]),
        );
        put(&mut store, "3", &page_doc(&[text("Pancakes, waffles")]));

        let hits = store.search("back", 10).unwrap();
        assert_eq!(ids(&hits), ["1", "2"]);
        assert_eq!(
            hits[1].snippet,
            vec![
                Segment::Text("Bring the ".into()),
                Segment::Hit("backpacking".into()),
                Segment::Text(" stove and two fuel cans.".into()),
            ]
        );
        assert_eq!(ids(&store.search("FUEL  cans!", 10).unwrap()), ["2"]);
        assert_eq!(ids(&store.search("pâncakes", 10).unwrap()), ["3"]);
        assert!(store.search("  ?? ", 10).unwrap().is_empty());
        assert!(store.search("\"unbalanced", 10).unwrap().is_empty());
        assert_eq!(store.search("a", 1).unwrap().len(), 1);
    }

    #[test]
    fn trashed_and_deleted_pages_leave_the_results() {
        let mut store = DocStore::open_in_memory().unwrap();
        let meta = meta_doc(&[entry("p", "Parent"), entry("c", "Child")]);
        put(&mut store, WS, &meta);
        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(
                doc,
                &[Entry {
                    id: "c",
                    title: "Child",
                    parent: Some("p"),
                    trashed: false,
                }],
            )
        });
        put(&mut store, "c", &page_doc(&[text("unique words #tagged")]));
        assert_eq!(ids(&store.search("unique", 10).unwrap()), ["c"]);

        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(
                doc,
                &[Entry {
                    id: "p",
                    title: "Parent",
                    parent: None,
                    trashed: true,
                }],
            )
        });
        assert!(store.search("unique", 10).unwrap().is_empty());
        assert!(store.tags().unwrap().is_empty());

        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(doc, &[entry("p", "Parent")]);
        });
        assert_eq!(ids(&store.search("unique", 10).unwrap()), ["c"]);

        put_diff(&mut store, WS, &meta, |doc| remove_entry(doc, "c"));
        assert!(store.search("unique", 10).unwrap().is_empty());
        store.delete("c").unwrap();
        assert!(store.search("unique", 10).unwrap().is_empty());
        assert!(store.pages_with_tag("tagged").unwrap().is_empty());
    }

    #[test]
    fn tasks_come_from_live_pages_outside_templates() {
        let mut store = DocStore::open_in_memory().unwrap();
        let child = |id: &'static str, parent: &'static str| Entry {
            id,
            title: id,
            parent: Some(parent),
            trashed: false,
        };
        let meta = meta_doc(&[
            entry("a", "A"),
            entry("tpl", "Template"),
            entry("gone", "Gone"),
        ]);
        set_entries(&meta, &[child("inner", "tpl"), child("b", "a")]);
        set_kind(&meta, "tpl", "template");
        put(&mut store, WS, &meta);
        put(
            &mut store,
            "a",
            &page_doc(&[
                Block::Task(false, vec![Inline::Text("Call "), Inline::Link("b")]),
                Block::Task(false, vec![]),
                Block::Task(true, vec![Inline::Text("Pay "), Inline::Due("2026-10-05")]),
            ]),
        );
        for id in ["b", "tpl", "inner", "gone"] {
            put(
                &mut store,
                id,
                &page_doc(&[Block::Task(false, vec![Inline::Text(id)])]),
            );
        }
        put_diff(&mut store, WS, &meta, |doc| {
            set_entries(
                doc,
                &[Entry {
                    id: "gone",
                    title: "Gone",
                    parent: None,
                    trashed: true,
                }],
            )
        });

        let tasks = store.tasks().unwrap();
        assert_eq!(
            tasks,
            vec![
                TaskEntry {
                    page_id: "a".into(),
                    position: 0,
                    text: vec![Segment::Text("Call ".into()), Segment::Link("b".into())],
                    checked: false,
                    due: None,
                },
                TaskEntry {
                    page_id: "a".into(),
                    position: 2,
                    text: vec![Segment::Text("Pay".into())],
                    checked: true,
                    due: Some("2026-10-05".into()),
                },
                TaskEntry {
                    page_id: "b".into(),
                    position: 0,
                    text: vec![Segment::Text("b".into())],
                    checked: false,
                    due: None,
                },
            ]
        );
    }

    #[test]
    fn tags_count_live_pages() {
        let mut store = DocStore::open_in_memory().unwrap();
        let meta = meta_doc(&[entry("a", "A"), entry("b", "B")]);
        put(&mut store, WS, &meta);
        let a = page_doc(&[text("#work and #Home")]);
        put(&mut store, "a", &a);
        put(&mut store, "b", &page_doc(&[text("only #work")]));
        assert_eq!(
            store.tags().unwrap(),
            vec![
                TagCount {
                    name: "home".into(),
                    count: 1
                },
                TagCount {
                    name: "work".into(),
                    count: 2
                },
            ]
        );
        assert_eq!(store.pages_with_tag("#Work").unwrap(), ["a", "b"]);

        put_diff(&mut store, "a", &a, |doc| {
            let root = doc.get_or_insert_xml_fragment("content");
            root.remove_range(&mut doc.transact_mut(), 0, 1);
        });
        assert_eq!(store.pages_with_tag("home").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn page_docs_indexed_before_their_entry_appear_once_listed() {
        let mut store = DocStore::open_in_memory().unwrap();
        put(&mut store, "early", &page_doc(&[text("arrived first")]));
        assert!(store.search("arrived", 10).unwrap().is_empty());
        put(&mut store, WS, &meta_doc(&[entry("early", "Early")]));
        assert_eq!(ids(&store.search("arrived", 10).unwrap()), ["early"]);
    }

    #[test]
    fn rebuild_and_version_change_restore_the_index() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("folio.db");
        {
            let mut store = DocStore::open(&path).unwrap();
            put(&mut store, WS, &meta_doc(&[entry("a", "Alpha")]));
            put(&mut store, "a", &page_doc(&[text("kept words")]));
            assert!(store.index_queue().unwrap().is_empty());
            store
                .set_setting(crate::store::INDEX_VERSION_KEY, "0")
                .unwrap();
        }
        let mut hub = DocHub::new(DocStore::open(&path).unwrap());
        assert!(hub.store().search("kept", 10).unwrap().is_empty());
        assert_eq!(hub.store().index_queue().unwrap().len(), 2);
        let run = hub.index_pending();
        assert_eq!((run.done, run.errors.len()), (2, 0));
        assert_eq!(ids(&hub.store().search("kept", 10).unwrap()), ["a"]);

        let run = {
            hub.reset_index().unwrap();
            hub.index_pending()
        };
        assert_eq!(run.done, 2);
        assert_eq!(ids(&hub.store().search("kept", 10).unwrap()), ["a"]);
    }

    #[test]
    fn hub_indexes_after_a_quiet_moment() {
        let mut hub = DocHub::new(DocStore::open_in_memory().unwrap());
        let meta = meta_doc(&[entry("a", "Notes")]);
        let state = meta
            .transact()
            .encode_state_as_update_v1(&StateVector::default());
        hub.apply_update(WS, &state, None).unwrap();
        let t0 = Instant::now();
        let delay = Duration::from_millis(400);
        assert_eq!(hub.index_idle(t0, delay, WORK_BUDGET).done, 0);
        assert!(hub.store().search("notes", 10).unwrap().is_empty());
        assert_eq!(
            hub.index_idle(t0 + Duration::from_secs(1), delay, WORK_BUDGET)
                .done,
            1
        );
        assert_eq!(ids(&hub.store().search("notes", 10).unwrap()), ["a"]);
        assert_eq!(
            hub.index_idle(t0 + Duration::from_secs(2), delay, WORK_BUDGET)
                .done,
            0
        );
    }

    #[test]
    fn context_is_trimmed_around_the_link() {
        let long_before = "word ".repeat(40);
        let long_after = "more ".repeat(60);
        let context = format!("{long_before}{LINK_OPEN}t{LINK_CLOSE}{long_after}");
        let segments = context_segments(&context, "t");
        assert_eq!(segments.len(), 3);
        let Segment::Text(before) = &segments[0] else {
            panic!()
        };
        let Segment::Text(after) = &segments[2] else {
            panic!()
        };
        assert!(before.starts_with('…') && before.chars().count() <= CONTEXT_BEFORE + 1);
        assert!(after.ends_with('…') && after.chars().count() <= CONTEXT_AFTER + 1);
        assert_eq!(segments[1], Segment::Link("t".into()));
        assert_eq!(
            text_of(&context_segments(
                &format!("x {LINK_OPEN}o{LINK_CLOSE} y"),
                "t"
            )),
            "x [[o]] y"
        );
    }

    #[test]
    fn match_expressions_are_quoted_prefixes() {
        assert_eq!(
            match_expression("Hello, wörld\"").as_deref(),
            Some("\"hello\"* \"wörld\"*")
        );
        assert_eq!(match_expression(" -- "), None);
    }

    #[test]
    fn search_over_a_thousand_pages_is_fast() {
        let mut store = DocStore::open_in_memory().unwrap();
        let words = [
            "garden", "server", "backup", "recipe", "travel", "budget", "meeting", "draft",
            "review", "camera", "violin", "harbor", "pepper", "rocket", "silver", "window",
        ];
        let entries: Vec<(String, String)> = (0..1000)
            .map(|i| {
                (
                    format!("page-{i:04}"),
                    format!("{} notes {i}", words[i % 16]),
                )
            })
            .collect();
        let meta = meta_doc(
            &entries
                .iter()
                .map(|(id, title)| entry(id, title))
                .collect::<Vec<_>>(),
        );
        put(&mut store, WS, &meta);
        let mut seed = 7u64;
        for (i, (id, _)) in entries.iter().enumerate() {
            let mut paragraphs = Vec::new();
            for _ in 0..12 {
                let mut line = String::new();
                for _ in 0..40 {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    line.push_str(words[(seed >> 33) as usize % 16]);
                    line.push(' ');
                }
                paragraphs.push(line);
            }
            paragraphs.push(format!("marker{i}"));
            let blocks: Vec<Block<'_>> = paragraphs.iter().map(|p| text(p)).collect();
            put(&mut store, id, &page_doc(&blocks));
        }

        for query in ["gar", "server backup", "marker512", "violin harbor rocket"] {
            store.search(query, 20).unwrap();
        }
        let start = Instant::now();
        let mut found = 0;
        for query in [
            "gar",
            "server backup",
            "marker512",
            "violin harbor rocket",
            "pe",
        ] {
            found += store.search(query, 20).unwrap().len();
        }
        let per_query = start.elapsed() / 5;
        assert!(found > 0);
        assert_eq!(ids(&store.search("marker512", 20).unwrap()), ["page-0512"]);
        eprintln!("search over 1,000 pages: {per_query:?} per query");
        assert!(
            per_query < Duration::from_millis(50),
            "search took {per_query:?} per query"
        );
    }
}
