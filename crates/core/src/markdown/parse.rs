use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag, TagEnd};

use crate::blocks::{Block, Cell, DEFAULT_CALLOUT_ICON, Inline, Marks, TaskItem};

pub trait Resolver {
    fn page(&mut self, target: &str) -> Option<String>;
    fn image(&mut self, target: &str) -> Option<String>;
}

pub fn parse(text: &str, resolver: &mut dyn Resolver) -> Vec<Block> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_WIKILINKS;
    let mut builder = Builder {
        resolver,
        stack: vec![Frame::Blocks(Container::Root, Vec::new())],
        marks: MarkState::default(),
        capture: None,
    };
    for event in Parser::new_ext(text, options) {
        builder.event(event);
    }
    builder.finish()
}

enum Container {
    Root,
    Quote,
    Details(Vec<Inline>),
}

enum InlineKind {
    Paragraph { implicit: bool },
    Heading(u8),
    Cell(bool),
}

enum Piece {
    Inline(Inline),
    Image(String, String),
}

enum Frame {
    Blocks(Container, Vec<Block>),
    Item(Option<bool>, Vec<Block>),
    Inline(InlineKind, Vec<Piece>),
    List(Option<u64>, Vec<(Option<bool>, Vec<Block>)>),
    Table(Vec<Vec<Cell>>),
    Row(Vec<Cell>),
    Code(Option<String>, String),
    Html(String),
}

#[derive(Default)]
struct MarkState {
    bold: u32,
    italic: u32,
    strike: u32,
    underline: u32,
    links: Vec<String>,
}

impl MarkState {
    fn current(&self) -> Marks {
        Marks {
            bold: self.bold > 0,
            italic: self.italic > 0,
            underline: self.underline > 0,
            strike: self.strike > 0,
            code: false,
            link: self.links.last().cloned(),
        }
    }
}

enum Capture {
    Wiki {
        dest: String,
        pothole: bool,
        text: String,
    },
    Page(String),
    Image {
        dest: String,
        wiki: bool,
        alt: String,
    },
}

struct Builder<'r> {
    resolver: &'r mut dyn Resolver,
    stack: Vec<Frame>,
    marks: MarkState,
    capture: Option<Capture>,
}

impl Builder<'_> {
    fn event(&mut self, event: Event<'_>) {
        if let Some(capture) = &mut self.capture {
            match event {
                Event::Text(s) | Event::Code(s) => {
                    match capture {
                        Capture::Wiki { text, .. } | Capture::Image { alt: text, .. } => {
                            text.push_str(&s)
                        }
                        Capture::Page(_) => {}
                    }
                    return;
                }
                Event::SoftBreak | Event::HardBreak => return,
                Event::End(TagEnd::Link | TagEnd::Image) => {}
                Event::Start(_) | Event::End(_) => return,
                _ => return,
            }
        }
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(s) => self.text(&s),
            Event::Code(s) => {
                let mut marks = self.marks.current();
                marks.code = true;
                self.push_inline(Inline::Text(s.to_string(), marks));
            }
            Event::Html(s) => {
                if let Some(Frame::Html(html)) = self.stack.last_mut() {
                    html.push_str(&s);
                }
            }
            Event::InlineHtml(s) => self.inline_html(&s),
            Event::SoftBreak | Event::HardBreak => self.push_inline(Inline::HardBreak),
            Event::Rule => self.add_block(Block::HorizontalRule),
            Event::TaskListMarker(checked) => {
                if let Some(Frame::Item(task, _)) = self.stack.last_mut() {
                    *task = Some(checked);
                }
            }
            Event::FootnoteReference(s) | Event::InlineMath(s) | Event::DisplayMath(s) => {
                self.text(&s)
            }
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => self.open(Frame::Inline(
                InlineKind::Paragraph { implicit: false },
                Vec::new(),
            )),
            Tag::Heading { level, .. } => {
                let level = match level {
                    HeadingLevel::H1 => 1,
                    HeadingLevel::H2 => 2,
                    _ => 3,
                };
                self.open(Frame::Inline(InlineKind::Heading(level), Vec::new()));
            }
            Tag::BlockQuote(_) => self.open(Frame::Blocks(Container::Quote, Vec::new())),
            Tag::CodeBlock(kind) => {
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .map(str::to_owned)
                        .filter(|l| !l.is_empty()),
                    CodeBlockKind::Indented => None,
                };
                self.open(Frame::Code(language, String::new()));
            }
            Tag::HtmlBlock => self.open(Frame::Html(String::new())),
            Tag::List(start) => self.open(Frame::List(start, Vec::new())),
            Tag::Item => self.open(Frame::Item(None, Vec::new())),
            Tag::Table(_) => self.open(Frame::Table(Vec::new())),
            Tag::TableHead | Tag::TableRow => self.stack.push(Frame::Row(Vec::new())),
            Tag::TableCell => {
                let header = matches!(self.stack.iter().rev().nth(1), Some(Frame::Table(rows)) if rows.is_empty());
                self.stack
                    .push(Frame::Inline(InlineKind::Cell(header), Vec::new()));
            }
            Tag::Emphasis => self.marks.italic += 1,
            Tag::Strong => self.marks.bold += 1,
            Tag::Strikethrough => self.marks.strike += 1,
            Tag::Link {
                link_type,
                dest_url,
                ..
            } => match link_type {
                LinkType::WikiLink { has_pothole } => {
                    self.capture = Some(Capture::Wiki {
                        dest: dest_url.to_string(),
                        pothole: has_pothole,
                        text: String::new(),
                    })
                }
                LinkType::Email => self.marks.links.push(format!("mailto:{dest_url}")),
                _ => {
                    let dest = dest_url.to_string();
                    match (!has_scheme(&dest))
                        .then(|| self.resolver.page(&percent_decode(&dest)))
                        .flatten()
                    {
                        Some(id) => self.capture = Some(Capture::Page(id)),
                        None => self.marks.links.push(dest),
                    }
                }
            },
            Tag::Image {
                link_type,
                dest_url,
                ..
            } => {
                self.capture = Some(Capture::Image {
                    dest: dest_url.to_string(),
                    wiki: matches!(link_type, LinkType::WikiLink { .. }),
                    alt: String::new(),
                })
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) => self.close_inline(),
            TagEnd::BlockQuote(_) => {
                self.close_until(|f| matches!(f, Frame::Blocks(Container::Quote, _)));
                if let Some(Frame::Blocks(_, blocks)) = self.stack.pop() {
                    let block = callout(blocks)
                        .unwrap_or_else(|blocks| Block::Blockquote(non_empty(blocks)));
                    self.add_block(block);
                }
            }
            TagEnd::CodeBlock => {
                if let Some(Frame::Code(language, mut text)) = self.stack.pop() {
                    if text.ends_with('\n') {
                        text.pop();
                    }
                    self.add_block(Block::CodeBlock(language, text));
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(Frame::Html(html)) = self.stack.pop() {
                    self.html_block(&html);
                }
            }
            TagEnd::List(_) => {
                self.close_until(|f| matches!(f, Frame::List(..)));
                if let Some(Frame::List(start, items)) = self.stack.pop() {
                    for block in lists(start, items) {
                        self.add_block(block);
                    }
                }
            }
            TagEnd::Item => {
                self.close_until(|f| matches!(f, Frame::Item(..)));
                if let Some(Frame::Item(task, blocks)) = self.stack.pop()
                    && let Some(Frame::List(_, items)) = self.stack.last_mut()
                {
                    items.push((task, blocks));
                }
            }
            TagEnd::TableCell => {
                if let Some(Frame::Inline(InlineKind::Cell(header), pieces)) = self.stack.pop() {
                    let content = self.finish_pieces(pieces);
                    if let Some(Frame::Row(cells)) = self.stack.last_mut() {
                        cells.push(Cell::new(header, non_empty(content)));
                    }
                }
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some(Frame::Row(cells)) = self.stack.pop()
                    && let Some(Frame::Table(rows)) = self.stack.last_mut()
                {
                    rows.push(cells);
                }
            }
            TagEnd::Table => {
                if let Some(Frame::Table(rows)) = self.stack.pop() {
                    self.add_block(Block::Table(rows));
                }
            }
            TagEnd::Emphasis => self.marks.italic = self.marks.italic.saturating_sub(1),
            TagEnd::Strong => self.marks.bold = self.marks.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.marks.strike = self.marks.strike.saturating_sub(1),
            TagEnd::Link => match self.capture.take() {
                Some(Capture::Wiki {
                    dest,
                    pothole,
                    text,
                }) => {
                    let target = dest
                        .split(['#', '^'])
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_owned();
                    match (!target.is_empty())
                        .then(|| self.resolver.page(&target))
                        .flatten()
                    {
                        Some(id) => self.push_inline(Inline::PageLink(id)),
                        None => {
                            let raw = if pothole {
                                format!("[[{dest}|{text}]]")
                            } else {
                                format!("[[{dest}]]")
                            };
                            self.text(&raw);
                        }
                    }
                }
                Some(Capture::Page(id)) => self.push_inline(Inline::PageLink(id)),
                _ => {
                    self.marks.links.pop();
                }
            },
            TagEnd::Image => {
                if let Some(Capture::Image { dest, wiki, alt }) = self.capture.take() {
                    self.image(dest, wiki, alt);
                }
            }
            _ => {}
        }
    }

    fn image(&mut self, dest: String, wiki: bool, alt: String) {
        if wiki {
            let target = dest.split('|').next().unwrap_or_default();
            if let Some(id) = self.resolver.image(target) {
                self.push_piece(Piece::Image(id, String::new()));
            } else if let Some(id) = self
                .resolver
                .page(target.split(['#', '^']).next().unwrap_or_default())
            {
                self.push_inline(Inline::PageLink(id));
            } else {
                self.text(&format!("![[{dest}]]"));
            }
            return;
        }
        if has_scheme(&dest) {
            let mut marks = self.marks.current();
            marks.link = Some(dest.clone());
            let text = if alt.is_empty() { dest } else { alt };
            self.push_inline(Inline::Text(text, marks));
            return;
        }
        match self.resolver.image(&percent_decode(&dest)) {
            Some(id) => self.push_piece(Piece::Image(id, alt)),
            None => {
                let text = if alt.is_empty() { dest } else { alt };
                self.text(&text);
            }
        }
    }

    fn text(&mut self, s: &str) {
        match self.stack.last_mut() {
            Some(Frame::Code(_, text) | Frame::Html(text)) => text.push_str(s),
            _ => {
                let marks = self.marks.current();
                self.push_inline(Inline::Text(s.to_owned(), marks));
            }
        }
    }

    fn inline_html(&mut self, html: &str) {
        let tag = html.trim().to_ascii_lowercase();
        match tag.as_str() {
            "<u>" | "<ins>" => self.marks.underline += 1,
            "</u>" | "</ins>" => self.marks.underline = self.marks.underline.saturating_sub(1),
            "<s>" | "<del>" | "<strike>" => self.marks.strike += 1,
            "</s>" | "</del>" | "</strike>" => {
                self.marks.strike = self.marks.strike.saturating_sub(1)
            }
            "<b>" | "<strong>" => self.marks.bold += 1,
            "</b>" | "</strong>" => self.marks.bold = self.marks.bold.saturating_sub(1),
            "<i>" | "<em>" => self.marks.italic += 1,
            "</i>" | "</em>" => self.marks.italic = self.marks.italic.saturating_sub(1),
            "<br>" | "<br/>" | "<br />" => self.push_inline(Inline::HardBreak),
            t if t.starts_with("<!--") => {}
            _ => self.text(html),
        }
    }

    fn html_block(&mut self, html: &str) {
        let Some(tokens) = details_tokens(html) else {
            self.add_block(Block::CodeBlock(
                Some("html".into()),
                html.trim_end().to_owned(),
            ));
            return;
        };
        for token in tokens {
            match token {
                DetailsToken::Open => {
                    self.open(Frame::Blocks(Container::Details(Vec::new()), Vec::new()))
                }
                DetailsToken::Summary(text) => {
                    if let Some(Frame::Blocks(Container::Details(summary), _)) =
                        self.stack.last_mut()
                    {
                        *summary = vec![Inline::text(text)];
                    }
                }
                DetailsToken::Close => {
                    self.close_implicit();
                    if matches!(
                        self.stack.last(),
                        Some(Frame::Blocks(Container::Details(_), _))
                    ) {
                        self.close_details();
                    }
                }
            }
        }
    }

    fn close_details(&mut self) {
        if let Some(Frame::Blocks(Container::Details(summary), blocks)) = self.stack.pop() {
            self.add_block(Block::Details(summary, non_empty(blocks)));
        }
    }

    fn open(&mut self, frame: Frame) {
        self.close_implicit();
        self.stack.push(frame);
    }

    fn close_implicit(&mut self) {
        if matches!(
            self.stack.last(),
            Some(Frame::Inline(InlineKind::Paragraph { implicit: true }, _))
        ) {
            self.close_inline();
        }
    }

    fn close_until(&mut self, done: impl Fn(&Frame) -> bool) {
        while let Some(top) = self.stack.last() {
            if done(top) || self.stack.len() == 1 {
                return;
            }
            match top {
                Frame::Inline(..) => self.close_inline(),
                Frame::Blocks(Container::Details(_), _) => self.close_details(),
                _ => return,
            }
        }
    }

    fn push_inline(&mut self, inline: Inline) {
        self.push_piece(Piece::Inline(inline));
    }

    fn push_piece(&mut self, piece: Piece) {
        if !matches!(self.stack.last(), Some(Frame::Inline(..))) {
            self.stack.push(Frame::Inline(
                InlineKind::Paragraph { implicit: true },
                Vec::new(),
            ));
        }
        if let Some(Frame::Inline(_, pieces)) = self.stack.last_mut() {
            pieces.push(piece);
        }
    }

    fn close_inline(&mut self) {
        let Some(Frame::Inline(kind, pieces)) = self.stack.pop() else {
            return;
        };
        match kind {
            InlineKind::Heading(level) => {
                let inlines = pieces
                    .into_iter()
                    .map(|p| match p {
                        Piece::Inline(i) => i,
                        Piece::Image(_, alt) => Inline::text(alt),
                    })
                    .collect();
                self.add_block(Block::Heading(level, normalize(inlines)));
            }
            InlineKind::Paragraph { .. } | InlineKind::Cell(_) => {
                for block in self.finish_pieces(pieces) {
                    self.add_block(block);
                }
            }
        }
    }

    fn finish_pieces(&mut self, pieces: Vec<Piece>) -> Vec<Block> {
        let mut blocks = Vec::new();
        let mut inlines = Vec::new();
        for piece in pieces {
            match piece {
                Piece::Inline(i) => inlines.push(i),
                Piece::Image(id, alt) => {
                    push_paragraph(&mut blocks, std::mem::take(&mut inlines));
                    blocks.push(Block::Image(id, alt));
                }
            }
        }
        push_paragraph(&mut blocks, inlines);
        blocks
    }

    fn add_block(&mut self, block: Block) {
        self.close_implicit();
        match self.stack.last_mut() {
            Some(Frame::Blocks(_, blocks) | Frame::Item(_, blocks)) => blocks.push(block),
            _ => {
                if let Some(Frame::Blocks(_, blocks)) = self.stack.first_mut() {
                    blocks.push(block);
                }
            }
        }
    }

    fn finish(mut self) -> Vec<Block> {
        while self.stack.len() > 1 {
            match self.stack.last() {
                Some(Frame::Blocks(Container::Details(_), _)) => self.close_details(),
                Some(Frame::Inline(..)) => self.close_inline(),
                _ => {
                    self.stack.pop();
                }
            }
        }
        match self.stack.pop() {
            Some(Frame::Blocks(_, blocks)) => blocks,
            _ => Vec::new(),
        }
    }
}

fn push_paragraph(blocks: &mut Vec<Block>, inlines: Vec<Inline>) {
    let mut inlines = normalize(inlines);
    while matches!(inlines.last(), Some(Inline::HardBreak)) {
        inlines.pop();
    }
    if let Some(Inline::Text(s, m)) = inlines.first_mut()
        && !m.code
    {
        *s = s.trim_start().to_owned();
    }
    if let Some(Inline::Text(s, m)) = inlines.last_mut()
        && !m.code
    {
        *s = s.trim_end().to_owned();
    }
    inlines.retain(|i| !matches!(i, Inline::Text(s, _) if s.is_empty()));
    if !inlines.is_empty() {
        blocks.push(Block::Paragraph(inlines));
    }
}

fn normalize(inlines: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::with_capacity(inlines.len());
    for inline in inlines {
        match (out.last_mut(), inline) {
            (_, Inline::Text(s, _)) if s.is_empty() => {}
            (Some(Inline::Text(prev, pm)), Inline::Text(s, m)) if *pm == m => prev.push_str(&s),
            (_, other) => out.push(other),
        }
    }
    out
}

fn non_empty(blocks: Vec<Block>) -> Vec<Block> {
    if blocks.is_empty() {
        vec![Block::Paragraph(Vec::new())]
    } else {
        blocks
    }
}

fn lists(start: Option<u64>, items: Vec<(Option<bool>, Vec<Block>)>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut index = 0u64;
    let mut iter = items.into_iter().peekable();
    while let Some((task, blocks)) = iter.next() {
        let mut run = vec![(task, blocks)];
        while iter
            .peek()
            .is_some_and(|(t, _)| t.is_some() == task.is_some())
        {
            run.push(iter.next().expect("peeked"));
        }
        let first = index;
        index += run.len() as u64;
        out.push(match (task.is_some(), start) {
            (true, _) => Block::TaskList(
                run.into_iter()
                    .map(|(checked, content)| TaskItem {
                        checked: checked.unwrap_or(false),
                        content: task_blocks(content),
                    })
                    .collect(),
            ),
            (false, Some(start)) => Block::OrderedList(
                u32::try_from(start + first).unwrap_or(u32::MAX),
                run.into_iter().map(|(_, b)| item_blocks(b)).collect(),
            ),
            (false, None) => {
                Block::BulletList(run.into_iter().map(|(_, b)| item_blocks(b)).collect())
            }
        });
    }
    out
}

fn item_blocks(mut blocks: Vec<Block>) -> Vec<Block> {
    if !matches!(blocks.first(), Some(Block::Paragraph(_))) {
        blocks.insert(0, Block::Paragraph(Vec::new()));
    }
    blocks
}

fn task_blocks(content: Vec<Block>) -> Vec<Block> {
    let mut blocks = item_blocks(content);
    if let Some(Block::Paragraph(inlines)) = blocks.first_mut() {
        *inlines = due_dates(std::mem::take(inlines));
    }
    blocks
}

const DUE_MARKERS: [&str; 3] = ["@", "📅 ", "📅"];

fn due_dates(inlines: Vec<Inline>) -> Vec<Inline> {
    let mut out = Vec::with_capacity(inlines.len());
    for inline in inlines {
        let Inline::Text(text, marks) = inline else {
            out.push(inline);
            continue;
        };
        if marks.code || marks.link.is_some() {
            out.push(Inline::Text(text, marks));
            continue;
        }
        let mut rest = text.as_str();
        while let Some((at, marker, date)) = next_due(rest) {
            if at > 0 {
                out.push(Inline::Text(rest[..at].to_owned(), marks.clone()));
            }
            out.push(Inline::DueDate(date.to_owned()));
            rest = &rest[at + marker.len() + date.len()..];
        }
        if !rest.is_empty() {
            out.push(Inline::Text(rest.to_owned(), marks));
        }
    }
    out
}

fn next_due(text: &str) -> Option<(usize, &'static str, &str)> {
    let mut best: Option<(usize, &'static str, &str)> = None;
    for marker in DUE_MARKERS {
        let mut from = 0;
        while let Some(found) = text[from..].find(marker) {
            let at = from + found;
            let start = at + marker.len();
            let date = text.get(start..start + 10).unwrap_or_default();
            let ends = text[start + date.len()..]
                .chars()
                .next()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '-'));
            if crate::time::is_date(date) && ends {
                if best.is_none_or(|(b, ..)| at < b) {
                    best = Some((at, marker, date));
                }
                break;
            }
            from = start;
        }
    }
    best
}

fn callout(mut blocks: Vec<Block>) -> Result<Block, Vec<Block>> {
    let Some(Block::Paragraph(first)) = blocks.first() else {
        return Err(blocks);
    };
    let Some(Inline::Text(text, marks)) = first.first() else {
        return Err(blocks);
    };
    let Some(close) = text
        .find(']')
        .filter(|_| text.starts_with("[!") && marks.is_plain())
    else {
        return Err(blocks);
    };
    let kind = text[2..close].to_ascii_lowercase();
    if kind.is_empty()
        || !kind
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(blocks);
    }
    let Some(Block::Paragraph(first)) = blocks.first_mut() else {
        unreachable!()
    };
    let mut rest = std::mem::take(first);
    let Inline::Text(head, _) = &mut rest[0] else {
        unreachable!()
    };
    let after_marker = head[close + 1..].to_owned();
    let break_at = rest.iter().position(|i| matches!(i, Inline::HardBreak));
    let title_inlines: Vec<Inline> = match break_at {
        Some(at) => rest
            .drain(..=at)
            .skip(1)
            .take(at.saturating_sub(1))
            .collect(),
        None => rest.drain(..).skip(1).collect(),
    };
    let mut title = after_marker;
    title.push_str(&crate::blocks::plain_text(&title_inlines));
    let title = title.trim_start_matches(['+', '-']).trim().to_owned();
    if rest.is_empty() {
        blocks.remove(0);
    } else {
        blocks[0] = Block::Paragraph(rest);
    }
    let emoji = !title.is_empty()
        && title.chars().count() <= 8
        && !title
            .chars()
            .any(|c| c.is_alphanumeric() || c.is_whitespace());
    let icon = if emoji {
        title.clone()
    } else {
        icon_for(&kind).to_owned()
    };
    if !title.is_empty() && !emoji {
        blocks.insert(
            0,
            Block::Paragraph(vec![Inline::Text(
                title,
                Marks {
                    bold: true,
                    ..Marks::default()
                },
            )]),
        );
    }
    Ok(Block::Callout(icon, non_empty(blocks)))
}

fn icon_for(kind: &str) -> &'static str {
    match kind {
        "tip" | "hint" => DEFAULT_CALLOUT_ICON,
        "warning" | "caution" | "attention" => "⚠️",
        "success" | "check" | "done" => "✅",
        "danger" | "error" | "important" | "bug" | "failure" | "fail" | "missing" => "❗",
        "info" | "abstract" | "summary" | "tldr" | "question" | "help" | "faq" => "ℹ️",
        _ => "📌",
    }
}

enum DetailsToken {
    Open,
    Summary(String),
    Close,
}

fn details_tokens(html: &str) -> Option<Vec<DetailsToken>> {
    let mut tokens = Vec::new();
    let mut rest = html.trim_start();
    while !rest.is_empty() {
        let lower = rest.to_ascii_lowercase();
        if lower.starts_with("<!--") {
            let end = rest.find("-->")? + 3;
            rest = rest[end..].trim_start();
        } else if lower.starts_with("<details")
            && matches!(lower.as_bytes().get(8), Some(b'>' | b' '))
        {
            let end = rest.find('>')? + 1;
            tokens.push(DetailsToken::Open);
            rest = rest[end..].trim_start();
        } else if lower.starts_with("</details>") {
            tokens.push(DetailsToken::Close);
            rest = rest[10..].trim_start();
        } else if lower.starts_with("<summary>") {
            let end = lower.find("</summary>")?;
            tokens.push(DetailsToken::Summary(unescape_html(rest[9..end].trim())));
            rest = rest[end + 10..].trim_start();
        } else {
            return None;
        }
    }
    Some(tokens)
}

fn unescape_html(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub fn has_scheme(dest: &str) -> bool {
    match dest.find(':') {
        Some(at) => {
            let scheme = &dest[..at];
            scheme.len() > 1
                && scheme
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        }
        None => dest.starts_with("//"),
    }
}

pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::tests::Res;

    fn t(s: &str) -> Inline {
        Inline::text(s)
    }

    fn p(inlines: Vec<Inline>) -> Block {
        Block::Paragraph(inlines)
    }

    fn bold(s: &str) -> Inline {
        Inline::Text(
            s.into(),
            Marks {
                bold: true,
                ..Marks::default()
            },
        )
    }

    fn italic(s: &str) -> Inline {
        Inline::Text(
            s.into(),
            Marks {
                italic: true,
                ..Marks::default()
            },
        )
    }

    fn parsed(text: &str) -> Vec<Block> {
        parse(text, &mut Res)
    }

    #[test]
    fn reads_due_dates_in_tasks_only() {
        let due = |d: &str| Inline::DueDate(d.into());
        assert_eq!(
            parsed(
                "- [ ] Call Sam @2026-10-05\n\
                 - [x] Ship 📅 2026-11-01 then @2026-02-30 and mail@2026-12-01x\n\
                 - [ ] `@2026-10-05` stays, **bold @2026-10-06**\n\n\
                 Not a task @2026-10-05"
            ),
            vec![
                Block::TaskList(vec![
                    TaskItem {
                        checked: false,
                        content: vec![p(vec![t("Call Sam "), due("2026-10-05")])],
                    },
                    TaskItem {
                        checked: true,
                        content: vec![p(vec![
                            t("Ship "),
                            due("2026-11-01"),
                            t(" then @2026-02-30 and mail@2026-12-01x"),
                        ])],
                    },
                    TaskItem {
                        checked: false,
                        content: vec![p(vec![
                            Inline::Text(
                                "@2026-10-05".into(),
                                Marks {
                                    code: true,
                                    ..Marks::default()
                                }
                            ),
                            t(" stays, "),
                            bold("bold "),
                            due("2026-10-06"),
                        ])],
                    },
                ]),
                p(vec![t("Not a task @2026-10-05")]),
            ]
        );
    }

    #[test]
    fn reads_obsidian_links_and_embeds() {
        assert_eq!(
            parsed("[[Gear list|my gear]] [[What Why#Section]] [[Missing]] [[Missing|shown]]"),
            vec![p(vec![
                Inline::PageLink("p1".into()),
                t(" "),
                Inline::PageLink("p3".into()),
                t(" [[Missing]] [[Missing|shown]]"),
            ])]
        );
        let image = "cd".repeat(32);
        assert_eq!(
            parsed(&format!(
                "Before ![[../_attachments/{image}.png]] after ![[Gear list]]"
            )),
            vec![
                p(vec![t("Before")]),
                Block::Image(image, String::new()),
                p(vec![t("after "), Inline::PageLink("p1".into())]),
            ]
        );
        assert_eq!(
            parsed("[the list](Gear%20list.md) and ![logo](https://example.com/logo.png)"),
            vec![p(vec![
                Inline::PageLink("p1".into()),
                t(" and "),
                Inline::Text(
                    "logo".into(),
                    Marks {
                        link: Some("https://example.com/logo.png".into()),
                        ..Marks::default()
                    }
                ),
            ])]
        );
    }

    #[test]
    fn reads_other_markdown_styles() {
        assert_eq!(
            parsed(
                "* a\n+ b\n\n__strong__ _em_\nnext line\n\n#### Deep\n\nline<br>break <u>under</u> <kbd>K</kbd>"
            ),
            vec![
                Block::BulletList(vec![vec![p(vec![t("a")])]]),
                Block::BulletList(vec![vec![p(vec![t("b")])]]),
                p(vec![
                    bold("strong"),
                    t(" "),
                    italic("em"),
                    Inline::HardBreak,
                    t("next line")
                ]),
                Block::Heading(3, vec![t("Deep")]),
                p(vec![
                    t("line"),
                    Inline::HardBreak,
                    t("break "),
                    Inline::Text(
                        "under".into(),
                        Marks {
                            underline: true,
                            ..Marks::default()
                        }
                    ),
                    t(" <kbd>K</kbd>"),
                ]),
            ]
        );
    }

    #[test]
    fn reads_callouts() {
        assert_eq!(
            parsed(
                "> [!note] Custom title\n> Body text\n\n> [!TIP]\n> Hint\n\n> [!warning]- ⚠️\n\n> [!info]"
            ),
            vec![
                Block::Callout(
                    "📌".into(),
                    vec![p(vec![bold("Custom title")]), p(vec![t("Body text")])]
                ),
                Block::Callout("💡".into(), vec![p(vec![t("Hint")])]),
                Block::Callout("⚠️".into(), vec![p(vec![])]),
                Block::Callout("ℹ️".into(), vec![p(vec![])]),
            ]
        );
        assert_eq!(
            parsed("> [not a callout]\n> text"),
            vec![Block::Blockquote(vec![p(vec![
                t("[not a callout]"),
                Inline::HardBreak,
                t("text")
            ])])]
        );
    }

    #[test]
    fn splits_mixed_task_lists_and_keeps_numbering() {
        assert_eq!(
            parsed("- [ ] task\n- plain\n- [x] done\n\n3. c\n4. [ ] d\n5. e"),
            vec![
                Block::TaskList(vec![TaskItem {
                    checked: false,
                    content: vec![p(vec![t("task")])]
                }]),
                Block::BulletList(vec![vec![p(vec![t("plain")])]]),
                Block::TaskList(vec![TaskItem {
                    checked: true,
                    content: vec![p(vec![t("done")])]
                }]),
                Block::OrderedList(3, vec![vec![p(vec![t("c")])]]),
                Block::TaskList(vec![TaskItem {
                    checked: false,
                    content: vec![p(vec![t("d")])]
                }]),
                Block::OrderedList(5, vec![vec![p(vec![t("e")])]]),
            ]
        );
    }

    #[test]
    fn keeps_unknown_html_as_code() {
        assert_eq!(
            parsed("<div align=\"center\">\n  <b>hi</b>\n</div>\n\n<!-- a comment -->\n\ntext"),
            vec![
                Block::CodeBlock(
                    Some("html".into()),
                    "<div align=\"center\">\n  <b>hi</b>\n</div>".into()
                ),
                p(vec![t("text")]),
            ]
        );
    }

    #[test]
    fn reads_details_written_by_hand() {
        assert_eq!(
            parsed(
                "<details><summary>Spoiler</summary>\n\nHidden\n\n- item\n\n</details>\n\nafter"
            ),
            vec![
                Block::Details(
                    vec![t("Spoiler")],
                    vec![
                        p(vec![t("Hidden")]),
                        Block::BulletList(vec![vec![p(vec![t("item")])]])
                    ]
                ),
                p(vec![t("after")]),
            ]
        );
        assert_eq!(
            parsed("<details>\n<summary>Never closed</summary>\n\ntext"),
            vec![Block::Details(
                vec![t("Never closed")],
                vec![p(vec![t("text")])]
            )]
        );
    }

    #[test]
    fn decodes_paths() {
        assert_eq!(percent_decode("a%20b%2Fc%zz%"), "a b/c%zz%");
        assert!(has_scheme("https://x"));
        assert!(has_scheme("mailto:a@b"));
        assert!(!has_scheme("C:/notes/a.md"));
        assert!(!has_scheme("notes/a.md"));
    }
}
