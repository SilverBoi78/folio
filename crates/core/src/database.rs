use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use yrs::{Any, Array, Doc, Map, MapRef, Out, ReadTxn, Transact};

use crate::Result;
use crate::markdown::frontmatter;
use crate::time::civil_date;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PropType {
    Title,
    Text,
    Number,
    Select,
    MultiSelect,
    Date,
    Checkbox,
    Url,
    Created,
    Edited,
}

impl PropType {
    fn parse(s: &str) -> Option<Self> {
        serde_json::from_value(Value::String(s.to_owned())).ok()
    }

    pub fn is_auto(self) -> bool {
        matches!(self, PropType::Title | PropType::Created | PropType::Edited)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub id: String,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub id: String,
    pub name: String,
    pub kind: PropType,
    pub order: String,
    pub options: Vec<SelectOption>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Schema {
    pub properties: Vec<Property>,
}

pub fn read_schema(doc: &Doc) -> Option<Schema> {
    let txn = doc.transact();
    let map = txn.get_map("schema")?;
    let mut properties: Vec<Property> = map
        .iter(&txn)
        .filter_map(|(id, value)| {
            let Out::YMap(entry) = value else {
                return None;
            };
            let kind = PropType::parse(&string(&txn, &entry, "type")?)?;
            if kind == PropType::Title {
                return None;
            }
            Some(Property {
                id: id.to_owned(),
                name: string(&txn, &entry, "name").unwrap_or_default(),
                kind,
                order: string(&txn, &entry, "order").unwrap_or_default(),
                options: read_options(&txn, &entry),
            })
        })
        .collect();
    properties.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
    Some(Schema { properties })
}

fn read_options<T: ReadTxn>(txn: &T, entry: &MapRef) -> Vec<SelectOption> {
    let Some(Out::YArray(options)) = entry.get(txn, "options") else {
        return Vec::new();
    };
    options
        .iter(txn)
        .filter_map(|option| {
            let Out::YMap(option) = option else {
                return None;
            };
            Some(SelectOption {
                id: string(txn, &option, "id")?,
                name: string(txn, &option, "name").unwrap_or_default(),
                color: string(txn, &option, "color").unwrap_or_default(),
            })
        })
        .collect()
}

fn string<T: ReadTxn>(txn: &T, map: &MapRef, key: &str) -> Option<String> {
    match map.get(txn, key) {
        Some(Out::Any(Any::String(s))) => Some(s.to_string()),
        _ => None,
    }
}

impl Schema {
    pub fn frontmatter(&self, props: &BTreeMap<String, Any>) -> frontmatter::Entries {
        let mut entries = frontmatter::Entries::new();
        for property in &self.properties {
            if property.kind.is_auto() {
                continue;
            }
            let Some(value) = props.get(&property.id).and_then(|v| property.export(v)) else {
                continue;
            };
            let mut key = property.name.trim().to_owned();
            if key.is_empty() {
                key = "Property".to_owned();
            }
            if crate::export::FRONTMATTER_KEYS.contains(&key.as_str())
                || key == crate::export::TEMPLATE_KEY
            {
                key = format!("{key} (property)");
            }
            let base = key.clone();
            let mut n = 2;
            while entries.iter().any(|(k, _)| *k == key) {
                key = format!("{base} ({n})");
                n += 1;
            }
            entries.push((key, value));
        }
        entries
    }
}

impl Property {
    fn option_name(&self, id: &str) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.id == id)
            .map(|o| o.name.as_str())
    }

    pub fn export(&self, value: &Any) -> Option<Any> {
        match (self.kind, value) {
            (PropType::Text | PropType::Url, Any::String(s)) if !s.is_empty() => {
                Some(value.clone())
            }
            (PropType::Number, Any::Number(n)) if n.as_f64().is_some_and(f64::is_finite) => {
                Some(value.clone())
            }
            (PropType::Select, Any::String(id)) => self.option_name(id).map(Any::from),
            (PropType::MultiSelect, Any::Array(ids)) => {
                let names: Vec<Any> = ids
                    .iter()
                    .filter_map(|id| match id {
                        Any::String(id) => self.option_name(id).map(Any::from),
                        _ => None,
                    })
                    .collect();
                (!names.is_empty()).then(|| Any::Array(names.into()))
            }
            (PropType::Date, Any::String(s)) => date_prefix(s).map(Any::from),
            (PropType::Checkbox, Any::Bool(b)) => Some(Any::Bool(*b)),
            _ => None,
        }
    }

    pub fn display(&self, value: &Any) -> String {
        match self.export(value) {
            Some(Any::String(s)) => s.to_string(),
            Some(Any::Number(n)) => frontmatter::format_number(n),
            Some(Any::Bool(true)) => "✓".to_owned(),
            Some(Any::Array(items)) => items
                .iter()
                .filter_map(|i| match i {
                    Any::String(s) => Some(s.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(", "),
            _ => String::new(),
        }
    }
}

fn date_prefix(s: &str) -> Option<&str> {
    let date = s.get(..10)?;
    let b = date.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    (digits(0..4) && b[4] == b'-' && digits(5..7) && b[7] == b'-' && digits(8..10)).then_some(date)
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    pub properties: HashMap<String, PropSpec>,
    pub filters: Vec<Filter>,
    pub sort: Option<Sort>,
    pub utc_offset: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropSpec {
    #[serde(rename = "type")]
    pub kind: PropType,
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    Is,
    IsNot,
    Contains,
    NotContains,
    Gt,
    Gte,
    Lt,
    Lte,
    Empty,
    NotEmpty,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    pub property: String,
    pub op: Op,
    #[serde(default)]
    pub value: Value,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sort {
    pub property: String,
    #[serde(default)]
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbRow {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub order: String,
    pub created_at: i64,
    pub edited_at: i64,
    #[serde(default)]
    pub props: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq)]
enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Options(Vec<usize>),
    Date(String),
    Bool(bool),
    Time(i64, String),
}

fn cell(row: &DbRow, key: &str, spec: &PropSpec, utc_offset: i64) -> Cell {
    let raw = row.props.get(key).unwrap_or(&Value::Null);
    let position = |id: &Value| {
        id.as_str()
            .and_then(|id| spec.options.iter().position(|o| o == id))
    };
    match spec.kind {
        PropType::Title => text_cell(&row.title),
        PropType::Text | PropType::Url => raw.as_str().map_or(Cell::Empty, text_cell),
        PropType::Number => match raw.as_f64() {
            Some(n) if n.is_finite() => Cell::Number(n),
            _ => Cell::Empty,
        },
        PropType::Select => position(raw).map_or(Cell::Empty, |p| Cell::Options(vec![p])),
        PropType::MultiSelect => {
            let positions: Vec<usize> = raw
                .as_array()
                .map(|ids| ids.iter().filter_map(position).collect())
                .unwrap_or_default();
            if positions.is_empty() {
                Cell::Empty
            } else {
                Cell::Options(positions)
            }
        }
        PropType::Date => raw
            .as_str()
            .and_then(date_prefix)
            .map_or(Cell::Empty, |d| Cell::Date(d.to_owned())),
        PropType::Checkbox => Cell::Bool(raw.as_bool().unwrap_or(false)),
        PropType::Created => time_cell(row.created_at, utc_offset),
        PropType::Edited => time_cell(row.edited_at.max(row.created_at), utc_offset),
    }
}

fn text_cell(s: &str) -> Cell {
    if s.trim().is_empty() {
        Cell::Empty
    } else {
        Cell::Text(s.to_lowercase())
    }
}

fn time_cell(ms: i64, utc_offset: i64) -> Cell {
    Cell::Time(ms, civil_date(ms + utc_offset * 60_000))
}

fn matches(cell: &Cell, op: Op, value: &Value, spec: &PropSpec) -> bool {
    match op {
        Op::Empty => return *cell == Cell::Empty,
        Op::NotEmpty => return *cell != Cell::Empty,
        _ => {}
    }
    match spec.kind {
        PropType::Title | PropType::Text | PropType::Url => {
            let Some(wanted) = value.as_str().map(str::to_lowercase) else {
                return true;
            };
            if wanted.is_empty() {
                return true;
            }
            let text = match cell {
                Cell::Text(t) => t.as_str(),
                _ => "",
            };
            match op {
                Op::Is => text == wanted,
                Op::IsNot => text != wanted,
                Op::Contains => text.contains(&wanted),
                Op::NotContains => !text.contains(&wanted),
                _ => true,
            }
        }
        PropType::Number => {
            let Some(wanted) = value.as_f64() else {
                return true;
            };
            let Cell::Number(n) = *cell else {
                return op == Op::IsNot;
            };
            compare(n.partial_cmp(&wanted), op)
        }
        PropType::Select | PropType::MultiSelect => {
            let Some(wanted) = value
                .as_str()
                .and_then(|id| spec.options.iter().position(|o| o == id))
            else {
                return true;
            };
            let has = matches!(cell, Cell::Options(p) if p.contains(&wanted));
            match op {
                Op::Is | Op::Contains => has,
                Op::IsNot | Op::NotContains => !has,
                _ => true,
            }
        }
        PropType::Date | PropType::Created | PropType::Edited => {
            let Some(wanted) = value.as_str().and_then(date_prefix) else {
                return true;
            };
            let date = match cell {
                Cell::Date(d) | Cell::Time(_, d) => d.as_str(),
                _ => return op == Op::IsNot,
            };
            compare(Some(date.cmp(wanted)), op)
        }
        PropType::Checkbox => {
            let Some(wanted) = value.as_bool() else {
                return true;
            };
            let checked = matches!(cell, Cell::Bool(true));
            match op {
                Op::Is => checked == wanted,
                Op::IsNot => checked != wanted,
                _ => true,
            }
        }
    }
}

fn compare(ord: Option<Ordering>, op: Op) -> bool {
    let Some(ord) = ord else {
        return false;
    };
    match op {
        Op::Is => ord == Ordering::Equal,
        Op::IsNot => ord != Ordering::Equal,
        Op::Gt => ord == Ordering::Greater,
        Op::Gte => ord != Ordering::Less,
        Op::Lt => ord == Ordering::Less,
        Op::Lte => ord != Ordering::Greater,
        _ => true,
    }
}

fn cmp_cells(a: &Cell, b: &Cell) -> Ordering {
    match (a, b) {
        (Cell::Text(a), Cell::Text(b)) | (Cell::Date(a), Cell::Date(b)) => a.cmp(b),
        (Cell::Number(a), Cell::Number(b)) => a.total_cmp(b),
        (Cell::Options(a), Cell::Options(b)) => a.cmp(b),
        (Cell::Bool(a), Cell::Bool(b)) => a.cmp(b),
        (Cell::Time(a, _), Cell::Time(b, _)) => a.cmp(b),
        _ => Ordering::Equal,
    }
}

fn tree_order(a: &DbRow, b: &DbRow) -> Ordering {
    a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id))
}

pub fn apply(mut rows: Vec<DbRow>, query: &Query) -> Vec<DbRow> {
    let offset = query.utc_offset;
    rows.retain(|row| {
        query
            .filters
            .iter()
            .all(|f| match query.properties.get(&f.property) {
                Some(spec) => matches(&cell(row, &f.property, spec, offset), f.op, &f.value, spec),
                None => true,
            })
    });
    match query
        .sort
        .as_ref()
        .and_then(|s| Some((s, query.properties.get(&s.property)?)))
    {
        Some((sort, spec)) => {
            let mut keyed: Vec<(Cell, DbRow)> = rows
                .into_iter()
                .map(|row| (cell(&row, &sort.property, spec, offset), row))
                .collect();
            keyed.sort_by(|(a, ra), (b, rb)| {
                let by_value = match (a == &Cell::Empty, b == &Cell::Empty) {
                    (true, true) => Ordering::Equal,
                    (true, false) => Ordering::Greater,
                    (false, true) => Ordering::Less,
                    (false, false) if sort.descending => cmp_cells(b, a),
                    (false, false) => cmp_cells(a, b),
                };
                by_value.then_with(|| tree_order(ra, rb))
            });
            keyed.into_iter().map(|(_, row)| row).collect()
        }
        None => {
            rows.sort_by(tree_order);
            rows
        }
    }
}

pub(crate) fn rows(conn: &Connection, database_id: &str, query: &Query) -> Result<Vec<DbRow>> {
    const LIVE: &str = "p.parent_id = ?1 AND p.listed = 1
         AND (p.trashed = 0 OR EXISTS (SELECT 1 FROM pages_idx d WHERE d.id = ?1 AND d.trashed = 1))";
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT p.id, p.title, p.ord, p.created_at, p.edited_at FROM pages_idx p WHERE {LIVE}"
    ))?;
    let mut by_id: HashMap<String, DbRow> = stmt
        .query_map(params![database_id], |row| {
            Ok(DbRow {
                id: row.get(0)?,
                title: row.get(1)?,
                order: row.get(2)?,
                created_at: row.get(3)?,
                edited_at: row.get(4)?,
                props: serde_json::Map::new(),
            })
        })?
        .map(|row| row.map(|r| (r.id.clone(), r)))
        .collect::<rusqlite::Result<_>>()?;

    let mut stmt = conn.prepare_cached(&format!(
        "SELECT x.page_id, x.key, x.value
         FROM props_idx x JOIN pages_idx p ON p.id = x.page_id WHERE {LIVE}"
    ))?;
    let props = stmt.query_map(params![database_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for prop in props {
        let (page_id, key, value) = prop?;
        if let (Some(row), Ok(value)) = (by_id.get_mut(&page_id), serde_json::from_str(&value)) {
            row.props.insert(key, value);
        }
    }
    for row in by_id.values_mut() {
        row.edited_at = row.edited_at.max(row.created_at);
    }
    Ok(apply(by_id.into_values().collect(), query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Deserialize)]
    struct Fixture {
        rows: Vec<DbRow>,
        cases: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        name: String,
        query: QueryJson,
        expected: Vec<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct QueryJson {
        #[serde(default)]
        filters: Vec<Filter>,
        sort: Option<Sort>,
        #[serde(default)]
        utc_offset: i64,
    }

    fn fixture() -> (Fixture, HashMap<String, PropSpec>) {
        let raw: Value = serde_json::from_str(include_str!("../fixtures/query.json")).unwrap();
        let properties = serde_json::from_value(raw["properties"].clone()).unwrap();
        (serde_json::from_value(raw).unwrap(), properties)
    }

    #[test]
    fn filters_and_sorts_match_the_shared_fixture() {
        let (fixture, properties) = fixture();
        assert!(fixture.cases.len() > 20);
        for case in fixture.cases {
            let query = Query {
                properties: properties.clone(),
                filters: case.query.filters,
                sort: case.query.sort,
                utc_offset: case.query.utc_offset,
            };
            let got: Vec<String> = apply(fixture.rows.clone(), &query)
                .into_iter()
                .map(|r| r.id)
                .collect();
            assert_eq!(got, case.expected, "{}", case.name);
        }
    }

    #[test]
    fn unknown_properties_and_incomplete_filters_are_ignored() {
        let (fixture, properties) = fixture();
        let all = apply(fixture.rows.clone(), &Query::default()).len();
        let query: Query = serde_json::from_value(json!({
            "properties": properties.iter().map(|(k, v)| (k.clone(), json!({
                "type": v.kind, "options": v.options
            }))).collect::<serde_json::Map<_, _>>(),
            "filters": [
                { "property": "missing", "op": "is", "value": "x" },
                { "property": "status", "op": "is" },
                { "property": "points", "op": "gt", "value": "ten" },
                { "property": "name", "op": "contains", "value": "" },
            ],
        }))
        .unwrap();
        assert_eq!(apply(fixture.rows, &query).len(), all);
    }

    mod store {
        use std::time::Duration;

        use web_time::Instant;

        use super::*;
        use crate::DocStore;
        use yrs::{MapPrelim, StateVector, Transact, XmlFragment, XmlTextPrelim};

        const WS: &str = "ws";

        fn entry(parent: Option<&str>, order: &str, kind: &str, trashed: bool) -> MapPrelim {
            MapPrelim::from([
                ("title".to_owned(), Any::from(format!("Row {order}"))),
                ("icon".to_owned(), Any::from("")),
                ("parentId".to_owned(), parent.map_or(Any::Null, Any::from)),
                ("order".to_owned(), Any::from(order)),
                ("kind".to_owned(), Any::from(kind)),
                ("createdAt".to_owned(), Any::from(1_790_000_000_000.0)),
                (
                    "trashedAt".to_owned(),
                    if trashed { Any::from(1.0) } else { Any::Null },
                ),
            ])
        }

        fn put(store: &mut DocStore, id: &str, doc: &Doc, before: &StateVector) {
            let update = doc.transact().encode_state_as_update_v1(before);
            store.apply_update(id, &update).unwrap();
            assert!(
                store
                    .index_docs(&[id.to_owned()], None)
                    .unwrap()
                    .errors
                    .is_empty()
            );
        }

        fn set_props(store: &mut DocStore, id: &str, doc: &Doc, props: &[(&str, Any)]) {
            let before = doc.transact().state_vector();
            let map = doc.get_or_insert_map("props");
            {
                let mut txn = doc.transact_mut();
                for (k, v) in props {
                    map.insert(&mut txn, *k, v.clone());
                }
            }
            put(store, id, doc, &before);
        }

        fn ids(rows: &[DbRow]) -> Vec<&str> {
            rows.iter().map(|r| r.id.as_str()).collect()
        }

        #[test]
        fn rows_come_from_the_index_without_opening_row_docs() {
            let mut store = DocStore::open_in_memory().unwrap();
            let meta = Doc::new();
            let pages = meta.get_or_insert_map("pages");
            {
                let mut txn = meta.transact_mut();
                pages.insert(&mut txn, "db", entry(None, "a0", "database", false));
                pages.insert(&mut txn, "r2", entry(Some("db"), "a2", "page", false));
                pages.insert(&mut txn, "r1", entry(Some("db"), "a1", "page", false));
                pages.insert(&mut txn, "r3", entry(Some("db"), "a3", "page", false));
                pages.insert(&mut txn, "gone", entry(Some("db"), "a4", "page", true));
                pages.insert(&mut txn, "other", entry(None, "a5", "page", false));
            }
            put(&mut store, WS, &meta, &StateVector::default());

            let r1 = Doc::new();
            set_props(
                &mut store,
                "r1",
                &r1,
                &[("status", Any::from("s1")), ("points", Any::from(3.0))],
            );
            let r2 = Doc::new();
            {
                let root = r2.get_or_insert_xml_fragment("content");
                let mut txn = r2.transact_mut();
                let p = root.push_back(&mut txn, yrs::XmlElementPrelim::empty("paragraph"));
                p.push_back(&mut txn, XmlTextPrelim::new("body"));
            }
            put(&mut store, "r2", &r2, &StateVector::default());
            let gone = Doc::new();
            set_props(&mut store, "gone", &gone, &[("status", Any::from("s1"))]);

            let rows = store.database_rows("db", &Query::default()).unwrap();
            assert_eq!(ids(&rows), ["r1", "r2", "r3"]);
            assert_eq!(rows[0].props["status"], Value::from("s1"));
            assert_eq!(rows[0].props["points"], Value::from(3.0));
            assert!(rows[1].props.is_empty());
            assert!(
                rows[0].edited_at > rows[0].created_at,
                "edited comes from the last update"
            );
            assert_eq!(
                rows[2].edited_at, rows[2].created_at,
                "a row without a doc was never edited"
            );
            assert_eq!(rows[0].edited_at, store.edited_at("r1").unwrap().unwrap());
            assert!(
                store
                    .database_rows("other", &Query::default())
                    .unwrap()
                    .is_empty()
            );

            let query: Query = serde_json::from_value(serde_json::json!({
                "properties": { "points": { "type": "number" } },
                "filters": [{ "property": "points", "op": "gte", "value": 3 }],
            }))
            .unwrap();
            assert_eq!(ids(&store.database_rows("db", &query).unwrap()), ["r1"]);
            set_props(&mut store, "r1", &r1, &[("points", Any::from(1.0))]);
            assert!(store.database_rows("db", &query).unwrap().is_empty());

            let before = meta.transact().state_vector();
            pages.insert(
                &mut meta.transact_mut(),
                "db",
                entry(None, "a0", "database", true),
            );
            put(&mut store, WS, &meta, &before);
            assert_eq!(
                ids(&store.database_rows("db", &Query::default()).unwrap()),
                ["r1", "r2", "r3", "gone"],
                "a database in the trash still shows its rows"
            );
        }

        #[test]
        fn five_hundred_rows_query_quickly() {
            let mut store = DocStore::open_in_memory().unwrap();
            let meta = Doc::new();
            let pages = meta.get_or_insert_map("pages");
            let keys = crate::order_key::keys_after(None, 500);
            {
                let mut txn = meta.transact_mut();
                pages.insert(&mut txn, "db", entry(None, "a0", "database", false));
                for (i, key) in keys.iter().enumerate() {
                    pages.insert(
                        &mut txn,
                        format!("row-{i:03}"),
                        entry(Some("db"), key, "page", false),
                    );
                }
            }
            put(&mut store, WS, &meta, &StateVector::default());
            for i in 0..500 {
                let doc = Doc::new();
                set_props(
                    &mut store,
                    &format!("row-{i:03}"),
                    &doc,
                    &[
                        ("status", Any::from(["s1", "s2", "s3"][i % 3])),
                        ("points", Any::from((i % 17) as f64)),
                        ("note", Any::from(format!("note number {i}"))),
                        ("done", Any::Bool(i % 2 == 0)),
                        ("due", Any::from(format!("2026-10-{:02}", i % 28 + 1))),
                    ],
                );
            }
            let query: Query = serde_json::from_value(serde_json::json!({
                "properties": {
                    "status": { "type": "select", "options": ["s1", "s2", "s3"] },
                    "points": { "type": "number" },
                    "note": { "type": "text" },
                    "done": { "type": "checkbox" },
                },
                "filters": [{ "property": "note", "op": "contains", "value": "number" }],
                "sort": { "property": "points", "descending": true },
            }))
            .unwrap();
            store.database_rows("db", &query).unwrap();
            let start = Instant::now();
            let rows = store.database_rows("db", &query).unwrap();
            let took = start.elapsed();
            assert_eq!(rows.len(), 500);
            assert_eq!(rows[0].props["points"], Value::from(16.0));
            eprintln!("500-row database query: {took:?}");
            assert!(took < Duration::from_millis(50), "query took {took:?}");
        }
    }

    fn schema() -> Schema {
        let option = |id: &str, name: &str| SelectOption {
            id: id.into(),
            name: name.into(),
            color: "blue".into(),
        };
        let prop = |id: &str, name: &str, kind, options| Property {
            id: id.into(),
            name: name.into(),
            kind,
            order: id.into(),
            options,
        };
        Schema {
            properties: vec![
                prop(
                    "a",
                    "Status",
                    PropType::Select,
                    vec![option("s1", "Doing"), option("s2", "Done")],
                ),
                prop(
                    "b",
                    "Tags",
                    PropType::MultiSelect,
                    vec![option("t1", "home"), option("t2", "work")],
                ),
                prop("c", "id", PropType::Number, vec![]),
                prop("d", "Status", PropType::Checkbox, vec![]),
                prop("e", "Due", PropType::Date, vec![]),
                prop("f", "Created", PropType::Created, vec![]),
                prop("g", "Note", PropType::Text, vec![]),
            ],
        }
    }

    #[test]
    fn rows_export_with_names_and_readable_values() {
        let props = BTreeMap::from([
            ("a".to_owned(), Any::from("s2")),
            (
                "b".to_owned(),
                Any::from(vec![Any::from("t2"), Any::from("gone"), Any::from("t1")]),
            ),
            ("c".to_owned(), Any::from(3.5)),
            ("d".to_owned(), Any::Bool(false)),
            ("e".to_owned(), Any::from("2026-10-01")),
            ("f".to_owned(), Any::from(5.0)),
            ("g".to_owned(), Any::from("")),
            ("zz".to_owned(), Any::from("not in the schema")),
        ]);
        let entries = schema().frontmatter(&props);
        assert_eq!(
            entries,
            vec![
                ("Status".to_owned(), Any::from("Done")),
                (
                    "Tags".to_owned(),
                    Any::from(vec![Any::from("work"), Any::from("home")])
                ),
                ("id (property)".to_owned(), Any::from(3.5)),
                ("Status (2)".to_owned(), Any::Bool(false)),
                ("Due".to_owned(), Any::from("2026-10-01")),
            ]
        );
        let schema = schema();
        assert_eq!(schema.properties[1].display(&props["b"]), "work, home");
        assert_eq!(schema.properties[3].display(&Any::Bool(true)), "✓");
        assert_eq!(schema.properties[0].display(&Any::from("nope")), "");
    }
}
