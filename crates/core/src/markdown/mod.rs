pub mod frontmatter;
pub mod parse;

use crate::blocks::{Block, Cell, Inline, Marks, TaskItem};

pub struct LinkedPage {
    pub title: String,
    pub wiki: String,
    pub href: Option<String>,
}

pub trait LinkContext {
    fn page(&self, page_id: &str) -> Option<LinkedPage>;
    fn image_src(&self, attachment: &str) -> String;
}

pub const DELETED_PAGE: &str = "Deleted page";

pub fn display_title(title: &str) -> &str {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        "Untitled"
    } else {
        trimmed
    }
}

pub fn to_markdown(blocks: &[Block], ctx: &dyn LinkContext) -> String {
    let body = render_blocks(blocks, ctx);
    if body.is_empty() { body } else { body + "\n" }
}

fn render_blocks(blocks: &[Block], ctx: &dyn LinkContext) -> String {
    let mut out = String::new();
    let mut last_bullet = '*';
    let mut last_ordered = ')';
    let mut prev_kind = ListKind::None;
    for block in blocks {
        let kind = list_kind(block);
        let rendered = match block {
            Block::BulletList(items) => {
                let marker = flip(&mut last_bullet, prev_kind == ListKind::Bullet, '-', '*');
                Some(render_list(
                    items.iter().map(|i| (None, i.as_slice())),
                    ctx,
                    |_| marker.to_string(),
                ))
            }
            Block::TaskList(items) => {
                let marker = flip(&mut last_bullet, prev_kind == ListKind::Bullet, '-', '*');
                Some(render_tasks(items, ctx, marker))
            }
            Block::OrderedList(start, items) => {
                let delim = flip(&mut last_ordered, prev_kind == ListKind::Ordered, '.', ')');
                Some(render_list(
                    items.iter().map(|i| (None, i.as_slice())),
                    ctx,
                    |i| format!("{}{delim}", *start as u64 + i as u64),
                ))
            }
            other => render_block(other, ctx),
        };
        let Some(rendered) = rendered else {
            continue;
        };
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(&rendered);
        prev_kind = kind;
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    None,
    Bullet,
    Ordered,
}

fn list_kind(block: &Block) -> ListKind {
    match block {
        Block::BulletList(_) | Block::TaskList(_) => ListKind::Bullet,
        Block::OrderedList(..) => ListKind::Ordered,
        _ => ListKind::None,
    }
}

fn flip(last: &mut char, adjacent: bool, first: char, second: char) -> char {
    let next = if adjacent && *last == first {
        second
    } else {
        first
    };
    *last = next;
    next
}

fn render_block(block: &Block, ctx: &dyn LinkContext) -> Option<String> {
    Some(match block {
        Block::Paragraph(inlines) => {
            let text = render_inline(inlines, ctx, Mode::Block);
            let text = text.trim_end();
            if text.is_empty() {
                return None;
            }
            text.to_owned()
        }
        Block::Heading(level, inlines) => {
            let hashes = "#".repeat((*level).clamp(1, 3) as usize);
            let text = escape_heading_end(render_inline(inlines, ctx, Mode::Heading).trim());
            if text.is_empty() {
                hashes
            } else {
                format!("{hashes} {text}")
            }
        }
        Block::Blockquote(inner) => quote(&render_blocks(inner, ctx)),
        Block::Callout(icon, inner) => {
            let marker = format!("[!{}] {icon}", callout_kind(icon));
            let body = render_blocks(inner, ctx);
            if body.is_empty() {
                quote(&marker)
            } else {
                quote(&format!("{marker}\n{body}"))
            }
        }
        Block::CodeBlock(language, text) => {
            let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
            let lang = language
                .as_deref()
                .filter(|l| !l.contains(['`', '\n', ' ']))
                .unwrap_or("");
            let text = text.strip_suffix('\n').unwrap_or(text);
            if text.is_empty() {
                format!("{fence}{lang}\n{fence}")
            } else {
                format!("{fence}{lang}\n{text}\n{fence}")
            }
        }
        Block::HorizontalRule => "---".to_owned(),
        Block::Details(summary, inner) => {
            let summary = crate::html::escape(&summary_text(summary, ctx));
            let body = render_blocks(inner, ctx);
            if body.is_empty() {
                format!("<details>\n<summary>{summary}</summary>\n\n</details>")
            } else {
                format!("<details>\n<summary>{summary}</summary>\n\n{body}\n\n</details>")
            }
        }
        Block::Table(rows) => render_table(rows, ctx)?,
        Block::Image(attachment, alt) => format!(
            "![{}]({})",
            escape_text(alt, false, Mode::Heading),
            destination(&ctx.image_src(attachment))
        ),
        Block::DatabaseView(database, _) => match ctx.page(database) {
            Some(page) => format!("![[{}]]", page.wiki),
            None => DELETED_PAGE.to_owned(),
        },
        Block::BulletList(_) | Block::OrderedList(..) | Block::TaskList(_) => {
            render_blocks(std::slice::from_ref(block), ctx)
        }
    })
}

pub fn summary_text(inlines: &[Inline], ctx: &dyn LinkContext) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(s, _) => out.push_str(s),
            Inline::HardBreak => out.push(' '),
            Inline::PageLink(id) => match ctx.page(id) {
                Some(page) => out.push_str(display_title(&page.title)),
                None => out.push_str(DELETED_PAGE),
            },
            Inline::DueDate(date) => {
                out.push('@');
                out.push_str(date);
            }
        }
    }
    out
}

pub fn callout_kind(icon: &str) -> &'static str {
    match icon {
        "💡" => "tip",
        "⚠️" | "⚠" => "warning",
        "✅" => "success",
        "❗" | "❗️" => "danger",
        "ℹ️" | "ℹ" => "info",
        _ => "note",
    }
}

fn quote(text: &str) -> String {
    if text.is_empty() {
        return ">".to_owned();
    }
    text.lines()
        .map(|l| {
            if l.is_empty() {
                ">".to_owned()
            } else {
                format!("> {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn render_tasks(items: &[TaskItem], ctx: &dyn LinkContext, marker: char) -> String {
    render_list(
        items
            .iter()
            .map(|t| (Some(t.checked), t.content.as_slice())),
        ctx,
        |_| marker.to_string(),
    )
}

fn render_list<'a>(
    items: impl Iterator<Item = (Option<bool>, &'a [Block])>,
    ctx: &dyn LinkContext,
    marker: impl Fn(usize) -> String,
) -> String {
    let mut out = String::new();
    let mut prev_loose = false;
    for (i, (task, blocks)) in items.enumerate() {
        let marker = marker(i);
        let indent = " ".repeat(marker.len() + 1);
        let mut body = render_item(blocks, ctx);
        if let Some(checked) = task {
            let check = if checked { "[x]" } else { "[ ]" };
            let starts_with_text = matches!(blocks.first(), Some(p @ Block::Paragraph(_)) if render_block(p, ctx).is_some());
            body = if starts_with_text {
                format!("{check} {body}")
            } else if body.is_empty() {
                check.to_owned()
            } else {
                format!("{check}\n{body}")
            };
        }
        let loose = body.contains("\n\n");
        if i > 0 {
            out.push_str(if loose || prev_loose { "\n\n" } else { "\n" });
        }
        prev_loose = loose;
        out.push_str(&marker);
        for (n, line) in body.split('\n').enumerate() {
            match (n, line.is_empty()) {
                (0, true) => {}
                (0, false) => {
                    out.push(' ');
                    out.push_str(line);
                }
                (_, true) => out.push('\n'),
                (_, false) => {
                    out.push('\n');
                    out.push_str(&indent);
                    out.push_str(line);
                }
            }
        }
    }
    out
}

fn render_item(blocks: &[Block], ctx: &dyn LinkContext) -> String {
    let mut out = String::new();
    for block in blocks {
        let Some(rendered) = render_block(block, ctx) else {
            continue;
        };
        if !out.is_empty() {
            let interrupts = match block {
                Block::BulletList(_) | Block::TaskList(_) => true,
                Block::OrderedList(start, _) => *start == 1,
                _ => false,
            };
            out.push_str(if interrupts { "\n" } else { "\n\n" });
        }
        out.push_str(&rendered);
    }
    out
}

fn render_table(rows: &[Vec<Cell>], ctx: &dyn LinkContext) -> Option<String> {
    if rows.is_empty() {
        return None;
    }
    let simple = rows.iter().flatten().all(|cell| {
        cell.colspan == 1
            && cell.rowspan == 1
            && cell
                .content
                .iter()
                .all(|b| matches!(b, Block::Paragraph(_)))
    });
    if !simple {
        return Some(crate::html::table(rows, ctx));
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let line = |cells: Vec<String>| format!("| {} |", cells.join(" | "));
    let mut lines = Vec::with_capacity(rows.len() + 1);
    for (r, row) in rows.iter().enumerate() {
        let mut cells: Vec<String> = row
            .iter()
            .map(|cell| {
                let mut inlines = Vec::new();
                for (i, block) in cell.content.iter().enumerate() {
                    if let Block::Paragraph(p) = block {
                        if i > 0 {
                            inlines.push(Inline::HardBreak);
                            inlines.push(Inline::HardBreak);
                        }
                        inlines.extend(p.iter().cloned());
                    }
                }
                render_inline(&inlines, ctx, Mode::TableCell)
                    .trim()
                    .to_owned()
            })
            .collect();
        cells.resize(cols, String::new());
        lines.push(line(cells));
        if r == 0 {
            lines.push(line(vec!["---".to_owned(); cols]));
        }
    }
    Some(lines.join("\n"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Block,
    Heading,
    TableCell,
}

#[derive(Clone, PartialEq, Eq)]
enum MarkKind {
    Link(String),
    Bold,
    Italic,
    Strike,
    Underline,
}

impl MarkKind {
    fn open(&self) -> &'static str {
        match self {
            MarkKind::Link(_) => "[",
            MarkKind::Bold => "**",
            MarkKind::Italic => "*",
            MarkKind::Strike => "~~",
            MarkKind::Underline => "<u>",
        }
    }

    fn close(&self) -> String {
        match self {
            MarkKind::Link(href) => format!("]({})", destination(href)),
            MarkKind::Bold => "**".into(),
            MarkKind::Italic => "*".into(),
            MarkKind::Strike => "~~".into(),
            MarkKind::Underline => "</u>".into(),
        }
    }
}

fn kinds(marks: &Marks) -> Vec<MarkKind> {
    let mut out = Vec::new();
    if let Some(href) = marks.link.as_ref().filter(|h| !h.is_empty()) {
        out.push(MarkKind::Link(href.clone()));
    }
    for (on, kind) in [
        (marks.bold, MarkKind::Bold),
        (marks.italic, MarkKind::Italic),
        (marks.strike, MarkKind::Strike),
        (marks.underline, MarkKind::Underline),
    ] {
        if on {
            out.push(kind);
        }
    }
    out
}

fn common(a: &Marks, b: &Marks) -> Marks {
    Marks {
        bold: a.bold && b.bold,
        italic: a.italic && b.italic,
        underline: a.underline && b.underline,
        strike: a.strike && b.strike,
        code: a.code && b.code,
        link: if a.link == b.link {
            a.link.clone()
        } else {
            None
        },
    }
}

fn normalize(inlines: &[Inline]) -> Vec<Inline> {
    let mut merged: Vec<Inline> = Vec::new();
    for inline in inlines {
        match (merged.last_mut(), inline) {
            (_, Inline::Text(s, _)) if s.is_empty() => {}
            (Some(Inline::Text(prev, pm)), Inline::Text(s, m)) if pm == m => prev.push_str(s),
            _ => merged.push(inline.clone()),
        }
    }
    let marks_at = |list: &[Inline], i: Option<usize>| match i.and_then(|i| list.get(i)) {
        Some(Inline::Text(_, m)) => m.clone(),
        _ => Marks::default(),
    };
    let mut out: Vec<Inline> = Vec::with_capacity(merged.len());
    for i in 0..merged.len() {
        let Inline::Text(text, marks) = &merged[i] else {
            out.push(merged[i].clone());
            continue;
        };
        if marks.code || marks.is_plain() {
            out.push(merged[i].clone());
            continue;
        }
        if text.trim().is_empty() {
            out.push(Inline::Text(text.clone(), Marks::default()));
            continue;
        }
        let prev = marks_at(&merged, i.checked_sub(1));
        let next = marks_at(&merged, Some(i + 1));
        let core = text.trim_start();
        let lead = &text[..text.len() - core.len()];
        let core_trimmed = core.trim_end();
        let trail = &core[core_trimmed.len()..];
        if !lead.is_empty() {
            out.push(Inline::Text(lead.to_owned(), common(marks, &prev)));
        }
        out.push(Inline::Text(core_trimmed.to_owned(), marks.clone()));
        if !trail.is_empty() {
            out.push(Inline::Text(trail.to_owned(), common(marks, &next)));
        }
    }
    out
}

fn render_inline(inlines: &[Inline], ctx: &dyn LinkContext, mode: Mode) -> String {
    let inlines = normalize(inlines);
    let mut out = String::new();
    let mut stack: Vec<MarkKind> = Vec::new();
    let mut line_start = mode == Mode::Block;
    let close_all = |out: &mut String, stack: &mut Vec<MarkKind>| {
        while let Some(kind) = stack.pop() {
            out.push_str(&kind.close());
        }
    };
    for inline in &inlines {
        match inline {
            Inline::Text(text, marks) => {
                let wanted = kinds(marks);
                let keep = stack.iter().take_while(|k| wanted.contains(k)).count();
                while stack.len() > keep {
                    let kind = stack.pop().expect("len > keep");
                    out.push_str(&kind.close());
                }
                for kind in wanted {
                    if !stack.contains(&kind) {
                        out.push_str(kind.open());
                        stack.push(kind);
                    }
                }
                let piece = if marks.code {
                    code_span(text)
                } else {
                    escape_text(text, line_start && stack.is_empty(), mode)
                };
                if !piece.is_empty() {
                    line_start = false;
                }
                out.push_str(&piece);
            }
            Inline::PageLink(id) => {
                close_all(&mut out, &mut stack);
                out.push_str(&wikilink(ctx, id, mode));
                line_start = false;
            }
            Inline::DueDate(date) => {
                close_all(&mut out, &mut stack);
                out.push('@');
                out.push_str(&escape_text(date, false, mode));
                line_start = false;
            }
            Inline::HardBreak => {
                close_all(&mut out, &mut stack);
                match mode {
                    Mode::Block => {
                        let trimmed = out.trim_end_matches([' ', '\t']).len();
                        out.truncate(trimmed);
                        out.push_str("\\\n");
                        line_start = true;
                    }
                    _ => out.push_str("<br>"),
                }
            }
        }
    }
    close_all(&mut out, &mut stack);
    out
}

fn wikilink(ctx: &dyn LinkContext, id: &str, mode: Mode) -> String {
    let Some(page) = ctx.page(id) else {
        return escape_text(DELETED_PAGE, false, mode);
    };
    let title = display_title(&page.title).replace("]]", "] ]");
    let last = page.wiki.rsplit('/').next().unwrap_or(&page.wiki);
    if last == title || mode == Mode::TableCell {
        format!("[[{}]]", page.wiki)
    } else {
        format!("[[{}|{}]]", page.wiki, title)
    }
}

fn destination(href: &str) -> String {
    let needs_brackets = href.is_empty()
        || href.contains([' ', '\t', '<', '>'])
        || href.matches('(').count() != href.matches(')').count();
    if !needs_brackets {
        return href.to_owned();
    }
    let inner: String = href
        .chars()
        .map(|c| match c {
            '<' => "%3C".to_owned(),
            '>' => "%3E".to_owned(),
            '\n' => String::new(),
            c => c.to_string(),
        })
        .collect();
    format!("<{inner}>")
}

fn longest_run(text: &str, c: char) -> usize {
    let mut best = 0;
    let mut run = 0;
    for ch in text.chars() {
        if ch == c {
            run += 1;
            best = best.max(run);
        } else {
            run = 0;
        }
    }
    best
}

fn code_span(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let fence = "`".repeat(longest_run(text, '`') + 1);
    let pad = text.starts_with('`')
        || text.ends_with('`')
        || (text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty());
    let pad = if pad { " " } else { "" };
    format!("{fence}{pad}{text}{pad}{fence}")
}

fn escape_text(text: &str, line_start: bool, mode: Mode) -> String {
    let text = if line_start { text.trim_start() } else { text };
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 8);
    if line_start && mode == Mode::Block {
        out.push_str(&escape_line_start(text));
    }
    let skip = out.chars().filter(|c| *c != '\\').count();
    for i in skip..chars.len() {
        let c = chars[i];
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        match c {
            '\\' | '`' | '*' | '~' | '[' | ']' => {
                out.push('\\');
                out.push(c);
            }
            '_' if !(prev.is_some_and(char::is_alphanumeric)
                && next.is_some_and(char::is_alphanumeric)) =>
            {
                out.push_str("\\_");
            }
            '<' if next
                .is_some_and(|n| n.is_ascii_alphabetic() || matches!(n, '/' | '!' | '?')) =>
            {
                out.push_str("\\<");
            }
            '&' if looks_like_entity(&chars[i + 1..]) => out.push_str("\\&"),
            '|' if mode == Mode::TableCell => out.push_str("\\|"),
            '\n' | '\r' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn escape_line_start(text: &str) -> String {
    let bytes = text.as_bytes();
    let hashes = text.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && matches!(bytes.get(hashes), None | Some(b' ' | b'\t')) {
        return format!("\\{}", &text[..hashes]);
    }
    if let Some(b'>' | b'-' | b'+' | b'=') = bytes.first() {
        return format!("\\{}", &text[..1]);
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits)
        && matches!(bytes.get(digits), Some(b'.' | b')'))
        && matches!(bytes.get(digits + 1), None | Some(b' ' | b'\t'))
    {
        return format!("{}\\{}", &text[..digits], &text[digits..=digits]);
    }
    String::new()
}

fn looks_like_entity(rest: &[char]) -> bool {
    let s: String = rest.iter().take(34).collect();
    let Some(end) = s.find(';') else {
        return false;
    };
    let name = &s[..end];
    if let Some(num) = name.strip_prefix('#') {
        let (digits, radix) = match num.strip_prefix(['x', 'X']) {
            Some(hex) => (hex, 16),
            None => (num, 10),
        };
        return !digits.is_empty()
            && digits.len() <= 7
            && digits.chars().all(|c| c.is_digit(radix));
    }
    name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
}

fn escape_heading_end(text: &str) -> String {
    let trimmed = text.trim_end_matches('#');
    let run = text.len() - trimmed.len();
    if run > 0 && (trimmed.is_empty() || trimmed.ends_with([' ', '\t'])) {
        format!("{trimmed}{}", "\\#".repeat(run))
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::parse::{Resolver, parse};
    use super::*;
    use crate::blocks::{Cell, TaskItem};

    pub(crate) struct Ctx;

    impl LinkContext for Ctx {
        fn page(&self, id: &str) -> Option<LinkedPage> {
            let (title, wiki) = match id {
                "p1" => ("Gear list", "Gear list"),
                "p2" => ("Notes", "Projects/Notes"),
                "p3" => ("What? Why", "What Why"),
                _ => return None,
            };
            Some(LinkedPage {
                title: title.into(),
                wiki: wiki.into(),
                href: None,
            })
        }

        fn image_src(&self, attachment: &str) -> String {
            format!("../_attachments/{attachment}.png")
        }
    }

    pub(crate) struct Res;

    impl Resolver for Res {
        fn page(&mut self, target: &str) -> Option<String> {
            match target {
                "Gear list" | "Gear list.md" => Some("p1".into()),
                "Projects/Notes" => Some("p2".into()),
                "What Why" => Some("p3".into()),
                _ => None,
            }
        }

        fn image(&mut self, target: &str) -> Option<String> {
            target
                .strip_prefix("../_attachments/")
                .and_then(|t| t.strip_suffix(".png"))
                .map(str::to_owned)
        }
    }

    fn t(s: &str) -> Inline {
        Inline::text(s)
    }

    fn m(s: &str, f: impl FnOnce(&mut Marks)) -> Inline {
        let mut marks = Marks::default();
        f(&mut marks);
        Inline::Text(s.into(), marks)
    }

    fn p(inlines: Vec<Inline>) -> Block {
        Block::Paragraph(inlines)
    }

    fn md(blocks: &[Block]) -> String {
        to_markdown(blocks, &Ctx)
    }

    fn round_trip(blocks: Vec<Block>) -> String {
        let text = md(&blocks);
        assert_eq!(parse(&text, &mut Res), blocks, "markdown was:\n{text}");
        text
    }

    #[test]
    fn writes_every_block_type() {
        let blocks = vec![
            Block::Heading(1, vec![t("Trip plan #travel")]),
            p(vec![
                t("See "),
                Inline::PageLink("p1".into()),
                t(" and "),
                Inline::PageLink("p3".into()),
            ]),
            Block::BulletList(vec![
                vec![p(vec![t("one")])],
                vec![
                    p(vec![t("two")]),
                    Block::BulletList(vec![vec![p(vec![t("nested")])]]),
                ],
            ]),
            Block::OrderedList(3, vec![vec![p(vec![t("three")])], vec![p(vec![t("four")])]]),
            Block::TaskList(vec![
                TaskItem {
                    checked: true,
                    content: vec![p(vec![t("done")])],
                },
                TaskItem {
                    checked: false,
                    content: vec![p(vec![
                        t("open "),
                        Inline::PageLink("p2".into()),
                        t(" by "),
                        Inline::DueDate("2026-10-05".into()),
                    ])],
                },
            ]),
            Block::Blockquote(vec![p(vec![
                t("Line one"),
                Inline::HardBreak,
                t("line two"),
            ])]),
            Block::CodeBlock(
                Some("js".into()),
                "const a = '```';\nconst b = '#notatag';".into(),
            ),
            Block::Callout(
                "⚠️".into(),
                vec![p(vec![t("Careful")]), p(vec![t("Really")])],
            ),
            Block::HorizontalRule,
            Block::Details(vec![t("More <info>")], vec![p(vec![t("Hidden")])]),
            Block::Table(vec![
                vec![
                    Cell::new(true, vec![p(vec![t("Item")])]),
                    Cell::new(true, vec![p(vec![t("Where")])]),
                ],
                vec![
                    Cell::new(false, vec![p(vec![t("Stove | fuel")])]),
                    Cell::new(false, vec![p(vec![Inline::PageLink("p3".into())])]),
                ],
            ]),
            Block::Image("ab".repeat(32), "the map".into()),
        ];
        let text = round_trip(blocks);
        let image = "ab".repeat(32);
        assert_eq!(
            text,
            format!(
                "# Trip plan #travel\n\n\
                 See [[Gear list]] and [[What Why|What? Why]]\n\n\
                 - one\n- two\n  - nested\n\n\
                 3. three\n4. four\n\n\
                 - [x] done\n- [ ] open [[Projects/Notes]] by @2026-10-05\n\n\
                 > Line one\\\n> line two\n\n\
                 ````js\nconst a = '```';\nconst b = '#notatag';\n````\n\n\
                 > [!warning] ⚠️\n> Careful\n>\n> Really\n\n\
                 ---\n\n\
                 <details>\n<summary>More &lt;info&gt;</summary>\n\nHidden\n\n</details>\n\n\
                 | Item | Where |\n| --- | --- |\n| Stove \\| fuel | [[What Why]] |\n\n\
                 ![the map](../_attachments/{image}.png)\n"
            )
        );
    }

    #[test]
    fn writes_marks_that_parse_back() {
        let text = round_trip(vec![p(vec![
            m("bold", |m| m.bold = true),
            t(" "),
            m("italic", |m| m.italic = true),
            t(" "),
            m("both", |m| {
                m.bold = true;
                m.italic = true
            }),
            t(" "),
            m("struck", |m| m.strike = true),
            t(" "),
            m("under", |m| m.underline = true),
            t(" "),
            m("a `tick`", |m| m.code = true),
            t(" "),
            m("site", |m| m.link = Some("https://example.com/a(b)".into())),
            t(" "),
            m("bold link", |m| {
                m.link = Some("https://example.com/x y".into());
                m.bold = true
            }),
        ])]);
        assert_eq!(
            text,
            "**bold** *italic* ***both*** ~~struck~~ <u>under</u> `` a `tick` `` [site](https://example.com/a(b)) [**bold link**](<https://example.com/x y>)\n"
        );
    }

    #[test]
    fn moves_spaces_outside_of_marks() {
        let text = md(&[p(vec![
            t("a"),
            m(" bold ", |m| m.bold = true),
            t("b"),
            m("   ", |m| m.italic = true),
        ])]);
        assert_eq!(text, "a **bold** b\n");
    }

    #[test]
    fn escapes_text_that_would_become_markup() {
        let lines = [
            "# not a heading",
            "- not a list",
            "+ nor this",
            "12. not ordered",
            "> not a quote",
            "---",
            "=",
            "*stars* and _under_ but snake_case stays",
            "[brackets] and [[not a link]] and ![x](y)",
            "<div> & &amp; AT&T",
            "a\\b `tick` ~tilde~",
            "#tag at the start is fine",
        ];
        for line in lines {
            let text = round_trip(vec![p(vec![t(line)])]);
            assert!(!text.contains('\n') || text.ends_with('\n'), "{text}");
        }
        assert_eq!(md(&[p(vec![t("#tag stays")])]), "#tag stays\n");
        assert_eq!(md(&[p(vec![t("snake_case stays")])]), "snake_case stays\n");
        round_trip(vec![Block::Heading(2, vec![t("Ends with #")])]);
        round_trip(vec![p(vec![
            t("after break"),
            Inline::HardBreak,
            t("- still text"),
        ])]);
    }

    #[test]
    fn adjacent_lists_stay_separate() {
        let text = round_trip(vec![
            Block::BulletList(vec![vec![p(vec![t("a")])]]),
            Block::BulletList(vec![vec![p(vec![t("b")])]]),
            Block::TaskList(vec![TaskItem {
                checked: false,
                content: vec![p(vec![t("c")])],
            }]),
            Block::OrderedList(1, vec![vec![p(vec![t("d")])]]),
            Block::OrderedList(1, vec![vec![p(vec![t("e")])]]),
        ]);
        assert_eq!(text, "- a\n\n* b\n\n- [ ] c\n\n1. d\n\n1) e\n");
    }

    #[test]
    fn list_items_hold_any_blocks() {
        round_trip(vec![Block::BulletList(vec![
            vec![p(vec![t("para")]), p(vec![t("second para")])],
            vec![p(vec![t("code")]), Block::CodeBlock(None, "x = 1".into())],
            vec![
                p(vec![t("ordered")]),
                Block::OrderedList(2, vec![vec![p(vec![t("two")])]]),
            ],
            vec![
                p(vec![]),
                Block::BulletList(vec![vec![p(vec![t("only nested")])]]),
            ],
        ])]);
        round_trip(vec![Block::TaskList(vec![TaskItem {
            checked: true,
            content: vec![
                p(vec![t("with child")]),
                Block::TaskList(vec![TaskItem {
                    checked: false,
                    content: vec![p(vec![t("child")])],
                }]),
            ],
        }])]);
    }

    #[test]
    fn complex_tables_fall_back_to_html() {
        let mut merged = Cell::new(false, vec![p(vec![t("wide")])]);
        merged.colspan = 2;
        let text = md(&[Block::Table(vec![vec![merged]])]);
        assert_eq!(
            text,
            "<table>\n<tr><td colspan=\"2\">wide</td></tr>\n</table>\n"
        );
    }

    #[test]
    fn deleted_links_and_empty_blocks() {
        assert_eq!(
            md(&[p(vec![t("to "), Inline::PageLink("gone".into())])]),
            "to Deleted page\n"
        );
        assert_eq!(
            md(&[p(vec![]), Block::Heading(2, vec![]), p(vec![])]),
            "##\n"
        );
        assert_eq!(md(&[]), "");
    }

    #[test]
    fn inline_databases_become_embeds() {
        let blocks = [
            Block::DatabaseView("p2".into(), Some("v1".into())),
            Block::DatabaseView("gone".into(), None),
        ];
        assert_eq!(md(&blocks), "![[Projects/Notes]]\n\nDeleted page\n");
        assert_eq!(
            parse("![[Projects/Notes]]", &mut Res),
            vec![p(vec![Inline::PageLink("p2".into())])],
            "importing the embed gives a link to the database"
        );
    }
}
