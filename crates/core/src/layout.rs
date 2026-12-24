use std::collections::{HashMap, HashSet};

use crate::extract::{PageEntry, break_cycles, trashed_ids};
use crate::markdown::display_title;

pub const ATTACHMENTS_DIR: &str = "_attachments";
const MAX_STEM_CHARS: usize = 100;
const MAX_STEM_BYTES: usize = 180;
const WINDOWS_RESERVED: &[&str] = &[
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedPage {
    pub id: String,
    pub title: String,
    pub icon: String,
    pub template: bool,
    pub created_at: i64,
    pub dir: Vec<String>,
    pub stem: String,
    pub wiki: String,
    pub children: Vec<usize>,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    pages: Vec<PlannedPage>,
    roots: Vec<usize>,
    by_id: HashMap<String, usize>,
}

impl PlannedPage {
    pub fn path(&self, ext: &str) -> String {
        let mut parts = self.dir.clone();
        parts.push(format!("{}.{ext}", self.stem));
        parts.join("/")
    }

    pub fn depth(&self) -> usize {
        self.dir.len()
    }

    pub fn needs_title(&self) -> bool {
        self.stem != self.title
    }
}

impl Layout {
    pub fn plan(entries: &[PageEntry], reserved: &[&str]) -> Layout {
        let mut entries = entries.to_vec();
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        break_cycles(&mut entries);
        let entries = entries.as_slice();
        let trashed = trashed_ids(entries);
        let live: HashMap<&str, &PageEntry> = entries
            .iter()
            .filter(|e| !trashed.contains(e.id.as_str()))
            .map(|e| (e.id.as_str(), e))
            .collect();
        let mut children: HashMap<Option<&str>, Vec<&PageEntry>> = HashMap::new();
        for entry in live.values() {
            let parent = entry.parent_id.as_deref().filter(|p| live.contains_key(p));
            children.entry(parent).or_default().push(entry);
        }
        for list in children.values_mut() {
            list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.id.cmp(&b.id)));
        }

        let mut layout = Layout::default();
        let mut visited = HashSet::new();
        layout.roots = layout.place(&children, None, &[], reserved, &mut visited);

        let mut stems: HashMap<String, usize> = HashMap::new();
        for page in &layout.pages {
            *stems.entry(page.stem.to_lowercase()).or_default() += 1;
        }
        for page in &mut layout.pages {
            page.wiki = if stems[&page.stem.to_lowercase()] == 1 {
                page.stem.clone()
            } else {
                let mut parts = page.dir.clone();
                parts.push(page.stem.clone());
                parts.join("/")
            };
        }
        layout
    }

    fn place(
        &mut self,
        children: &HashMap<Option<&str>, Vec<&PageEntry>>,
        parent: Option<&str>,
        dir: &[String],
        reserved: &[&str],
        visited: &mut HashSet<String>,
    ) -> Vec<usize> {
        let Some(siblings) = children.get(&parent) else {
            return Vec::new();
        };
        let mut by_age: Vec<&&PageEntry> = siblings.iter().collect();
        by_age.sort_by(|a, b| a.id.cmp(&b.id));
        let mut taken: HashSet<String> = reserved.iter().map(|r| r.to_lowercase()).collect();
        let mut stems: HashMap<&str, String> = HashMap::new();
        for entry in by_age {
            let base = sanitize(&entry.title);
            let mut stem = base.clone();
            let mut n = 2;
            while !taken.insert(stem.to_lowercase()) {
                stem = format!("{base} ({n})");
                n += 1;
            }
            stems.insert(entry.id.as_str(), stem);
        }

        let mut placed = Vec::new();
        for entry in siblings {
            if !visited.insert(entry.id.clone()) {
                continue;
            }
            let index = self.pages.len();
            let stem = stems.remove(entry.id.as_str()).unwrap_or_default();
            self.by_id.insert(entry.id.clone(), index);
            self.pages.push(PlannedPage {
                id: entry.id.clone(),
                title: entry.title.trim().to_owned(),
                icon: entry.icon.clone(),
                template: entry.kind == "template",
                created_at: entry.created_at,
                dir: dir.to_vec(),
                stem: stem.clone(),
                wiki: String::new(),
                children: Vec::new(),
            });
            let mut child_dir = dir.to_vec();
            child_dir.push(stem);
            let kids = self.place(children, Some(entry.id.as_str()), &child_dir, &[], visited);
            self.pages[index].children = kids;
            placed.push(index);
        }
        placed
    }

    pub fn pages(&self) -> &[PlannedPage] {
        &self.pages
    }

    pub fn roots(&self) -> impl Iterator<Item = &PlannedPage> {
        self.roots.iter().map(|&i| &self.pages[i])
    }

    pub fn children(&self, page: &PlannedPage) -> impl Iterator<Item = &PlannedPage> {
        page.children.iter().map(|&i| &self.pages[i])
    }

    pub fn get(&self, id: &str) -> Option<&PlannedPage> {
        self.by_id.get(id).map(|&i| &self.pages[i])
    }

    pub fn len(&self) -> usize {
        self.pages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }
}

pub fn relative_path(from_dir: &[String], to: &str) -> String {
    let to_parts: Vec<&str> = to.split('/').collect();
    let (to_dir, file) = to_parts.split_at(to_parts.len() - 1);
    let common = from_dir
        .iter()
        .zip(to_dir)
        .take_while(|(a, b)| a.as_str() == **b)
        .count();
    let mut parts: Vec<String> = vec!["..".to_owned(); from_dir.len() - common];
    parts.extend(to_dir[common..].iter().map(|s| (*s).to_owned()));
    parts.push(file[0].to_owned());
    parts.join("/")
}

pub fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn sanitize(title: &str) -> String {
    let mut stem = String::with_capacity(title.len());
    for c in display_title(title).chars() {
        match c {
            '/' | '\\' | ':' | '|' => stem.push('-'),
            '*' | '?' | '"' | '<' | '>' | '#' | '^' | '[' | ']' => {}
            c if c.is_control() => stem.push(' '),
            c => stem.push(c),
        }
    }
    let mut stem: String = stem.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((end, _)) = stem.char_indices().nth(MAX_STEM_CHARS) {
        stem.truncate(end);
    }
    while stem.len() > MAX_STEM_BYTES {
        stem.pop();
    }
    let stem = stem
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_owned();
    if stem.is_empty() {
        return "Untitled".to_owned();
    }
    let base = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if WINDOWS_RESERVED.contains(&base.as_str()) {
        return format!("{stem}_");
    }
    stem
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str, parent: Option<&str>, order: &str) -> PageEntry {
        PageEntry {
            id: id.into(),
            title: title.into(),
            icon: String::new(),
            parent_id: parent.map(Into::into),
            order: order.into(),
            kind: "page".into(),
            created_at: 0,
            trashed_at: None,
        }
    }

    fn paths(layout: &Layout) -> Vec<String> {
        layout.pages().iter().map(|p| p.path("md")).collect()
    }

    #[test]
    fn sanitizes_titles_into_portable_file_names() {
        assert_eq!(sanitize("Plans: 2026/27"), "Plans- 2026-27");
        assert_eq!(
            sanitize("What? *Really* <x> [y] #z ^q"),
            "What Really x y z q"
        );
        assert_eq!(sanitize("  ..hidden..  "), "hidden");
        assert_eq!(sanitize(""), "Untitled");
        assert_eq!(sanitize("???"), "Untitled");
        assert_eq!(sanitize("CON"), "CON_");
        assert_eq!(sanitize("nul.txt"), "nul.txt_");
        assert_eq!(sanitize("Café ☕"), "Café ☕");
        assert_eq!(sanitize(&"x".repeat(300)).len(), 100);
        assert_eq!(sanitize(&"記".repeat(300)), "記".repeat(60));
        assert_eq!(sanitize(&"🗒".repeat(300)), "🗒".repeat(45));
    }

    #[test]
    fn mirrors_the_tree_with_folders_for_children() {
        let entries = vec![
            entry("01", "Projects", None, "a0"),
            entry("02", "Alpha", Some("01"), "a0"),
            entry("03", "Notes", Some("02"), "a0"),
            entry("04", "Inbox", None, "a1"),
            entry("05", "Orphan", Some("missing"), "a2"),
        ];
        let layout = Layout::plan(&entries, &[ATTACHMENTS_DIR]);
        assert_eq!(
            paths(&layout),
            [
                "Projects.md",
                "Projects/Alpha.md",
                "Projects/Alpha/Notes.md",
                "Inbox.md",
                "Orphan.md"
            ]
        );
        let roots: Vec<&str> = layout.roots().map(|p| p.id.as_str()).collect();
        assert_eq!(roots, ["01", "04", "05"]);
    }

    #[test]
    fn resolves_collisions_by_age_and_links_by_path() {
        let entries = vec![
            entry("02", "Notes", None, "a0"),
            entry("01", "notes", None, "a1"),
            entry("03", "Notes (2)", None, "a2"),
            entry("04", "Work", None, "a3"),
            entry("05", "Notes", Some("04"), "a0"),
            entry("06", "_attachments", None, "a4"),
        ];
        let layout = Layout::plan(&entries, &[ATTACHMENTS_DIR]);
        assert_eq!(
            paths(&layout),
            [
                "Notes (2).md",
                "notes.md",
                "Notes (2) (2).md",
                "Work.md",
                "Work/Notes.md",
                "_attachments (2).md"
            ]
        );
        let wiki = |id: &str| layout.get(id).unwrap().wiki.clone();
        assert_eq!(wiki("02"), "Notes (2)");
        assert_eq!(wiki("01"), "notes");
        assert_eq!(wiki("05"), "Work/Notes");
        assert_eq!(wiki("04"), "Work");
        assert!(layout.get("02").unwrap().needs_title());
        assert!(!layout.get("05").unwrap().needs_title());
    }

    #[test]
    fn leaves_out_trashed_pages_and_their_children() {
        let mut parent = entry("01", "Old", None, "a0");
        parent.trashed_at = Some(1);
        let entries = vec![
            parent,
            entry("02", "Child", Some("01"), "a0"),
            entry("03", "Kept", None, "a1"),
        ];
        let layout = Layout::plan(&entries, &[]);
        assert_eq!(paths(&layout), ["Kept.md"]);
        assert!(layout.get("02").is_none());
    }

    #[test]
    fn survives_parent_cycles() {
        let entries = vec![
            entry("01", "A", Some("02"), "a0"),
            entry("02", "B", Some("01"), "a0"),
            entry("03", "C", None, "a0"),
        ];
        let layout = Layout::plan(&entries, &[]);
        assert_eq!(paths(&layout), ["A.md", "A/B.md", "C.md"]);
    }

    #[test]
    fn computes_relative_paths() {
        let dir = |s: &str| {
            s.split('/')
                .filter(|p| !p.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(relative_path(&dir(""), "a/b.md"), "a/b.md");
        assert_eq!(relative_path(&dir("a/b"), "a/c/d.md"), "../c/d.md");
        assert_eq!(relative_path(&dir("a"), "x.md"), "../x.md");
        assert_eq!(
            encode_path("My notes/Q&A (1).html"),
            "My%20notes/Q%26A%20%281%29.html"
        );
    }
}
