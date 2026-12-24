use crate::blocks::{Block, Cell, Inline, Marks};
use crate::markdown::{DELETED_PAGE, LinkContext, display_title};

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

pub fn safe_href(href: &str) -> Option<&str> {
    let href = href.trim();
    let scheme_end = href.find(':');
    let first_special = href.find(['/', '?', '#']);
    let has_scheme = matches!((scheme_end, first_special), (Some(c), Some(s)) if c < s)
        || (scheme_end.is_some() && first_special.is_none());
    if !has_scheme {
        return Some(href);
    }
    let scheme = href[..scheme_end.unwrap_or(0)].to_ascii_lowercase();
    matches!(scheme.as_str(), "http" | "https" | "mailto" | "tel").then_some(href)
}

pub fn render_blocks(blocks: &[Block], ctx: &dyn LinkContext) -> String {
    let mut out = String::new();
    for block in blocks {
        render_block(block, ctx, &mut out);
    }
    out
}

fn render_block(block: &Block, ctx: &dyn LinkContext, out: &mut String) {
    match block {
        Block::Paragraph(inlines) => {
            if !inlines.is_empty() {
                out.push_str(&format!("<p>{}</p>\n", render_inline(inlines, ctx)));
            }
        }
        Block::Heading(level, inlines) => {
            let level = (*level).clamp(1, 3);
            out.push_str(&format!(
                "<h{level}>{}</h{level}>\n",
                render_inline(inlines, ctx)
            ));
        }
        Block::BulletList(items) => {
            out.push_str("<ul>\n");
            for item in items {
                out.push_str(&format!(
                    "<li>{}</li>\n",
                    render_blocks(item, ctx).trim_end()
                ));
            }
            out.push_str("</ul>\n");
        }
        Block::OrderedList(start, items) => {
            if *start == 1 {
                out.push_str("<ol>\n");
            } else {
                out.push_str(&format!("<ol start=\"{start}\">\n"));
            }
            for item in items {
                out.push_str(&format!(
                    "<li>{}</li>\n",
                    render_blocks(item, ctx).trim_end()
                ));
            }
            out.push_str("</ol>\n");
        }
        Block::TaskList(items) => {
            out.push_str("<ul class=\"tasks\">\n");
            for item in items {
                let checked = if item.checked { " checked" } else { "" };
                out.push_str(&format!(
                    "<li><input type=\"checkbox\" disabled{checked}><div>{}</div></li>\n",
                    render_blocks(&item.content, ctx).trim_end()
                ));
            }
            out.push_str("</ul>\n");
        }
        Block::Blockquote(inner) => {
            out.push_str(&format!(
                "<blockquote>\n{}</blockquote>\n",
                render_blocks(inner, ctx)
            ));
        }
        Block::CodeBlock(language, text) => {
            let class = language
                .as_deref()
                .map(|l| format!(" class=\"language-{}\"", escape(l)))
                .unwrap_or_default();
            let text = text.strip_suffix('\n').unwrap_or(text);
            out.push_str(&format!(
                "<pre><code{class}>{}</code></pre>\n",
                escape(text)
            ));
        }
        Block::Callout(icon, inner) => {
            out.push_str(&format!(
                "<div class=\"callout\"><span class=\"callout-icon\">{}</span><div>\n{}</div></div>\n",
                escape(icon),
                render_blocks(inner, ctx)
            ));
        }
        Block::HorizontalRule => out.push_str("<hr>\n"),
        Block::Details(summary, inner) => {
            out.push_str(&format!(
                "<details>\n<summary>{}</summary>\n{}</details>\n",
                render_inline(summary, ctx),
                render_blocks(inner, ctx)
            ));
        }
        Block::Table(rows) => {
            out.push_str(&table(rows, ctx));
            out.push('\n');
        }
        Block::Image(attachment, alt) => {
            out.push_str(&format!(
                "<figure><img src=\"{}\" alt=\"{}\"></figure>\n",
                escape(&ctx.image_src(attachment)),
                escape(alt)
            ));
        }
        Block::DatabaseView(database, _) => {
            out.push_str(&format!(
                "<p class=\"database\">{}</p>\n",
                render_inline(&[Inline::PageLink(database.clone())], ctx)
            ));
        }
    }
}

pub fn table(rows: &[Vec<Cell>], ctx: &dyn LinkContext) -> String {
    let mut out = String::from("<table>\n");
    for row in rows {
        out.push_str("<tr>");
        for cell in row {
            let tag = if cell.header { "th" } else { "td" };
            let mut attrs = String::new();
            if cell.colspan > 1 {
                attrs.push_str(&format!(" colspan=\"{}\"", cell.colspan));
            }
            if cell.rowspan > 1 {
                attrs.push_str(&format!(" rowspan=\"{}\"", cell.rowspan));
            }
            let content = match cell.content.as_slice() {
                [Block::Paragraph(inlines)] => render_inline(inlines, ctx),
                blocks => render_blocks(blocks, ctx).trim_end().to_owned(),
            };
            out.push_str(&format!("<{tag}{attrs}>{content}</{tag}>"));
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>");
    out
}

fn render_inline(inlines: &[Inline], ctx: &dyn LinkContext) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text, marks) => out.push_str(&wrap(&escape(text), marks)),
            Inline::HardBreak => out.push_str("<br>"),
            Inline::DueDate(date) => {
                let date = escape(date);
                out.push_str(&format!(
                    "<time class=\"due\" datetime=\"{date}\">{date}</time>"
                ));
            }
            Inline::PageLink(id) => match ctx.page(id) {
                Some(page) => {
                    let title = escape(display_title(&page.title));
                    match page.href {
                        Some(href) => out.push_str(&format!(
                            "<a class=\"page-link\" href=\"{}\">{title}</a>",
                            escape(&href)
                        )),
                        None => out.push_str(&format!("<span class=\"page-link\">{title}</span>")),
                    }
                }
                None => out.push_str(&format!(
                    "<span class=\"page-link deleted\">{DELETED_PAGE}</span>"
                )),
            },
        }
    }
    out
}

fn wrap(text: &str, marks: &Marks) -> String {
    let mut s = text.to_owned();
    if marks.code {
        s = format!("<code>{s}</code>");
    }
    for (on, tag) in [
        (marks.underline, "u"),
        (marks.strike, "s"),
        (marks.italic, "em"),
        (marks.bold, "strong"),
    ] {
        if on {
            s = format!("<{tag}>{s}</{tag}>");
        }
    }
    if let Some(href) = marks.link.as_deref().and_then(safe_href) {
        s = format!("<a href=\"{}\">{s}</a>", escape(href));
    }
    s
}

pub fn document(title: &str, icon: &str, body: &str) -> String {
    let heading = if icon.is_empty() {
        escape(title)
    } else {
        format!("{} {}", escape(icon), escape(title))
    };
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n<style>{STYLE}</style>\n</head>\n<body>\n<main>\n<h1 class=\"title\">{heading}</h1>\n{body}</main>\n</body>\n</html>\n",
        escape(title)
    )
}

const STYLE: &str = r#"
:root { color-scheme: light dark; --fg: #1f2328; --muted: #656d76; --bg: #ffffff; --soft: #f3f4f6; --line: #d8dee4; --accent: #2f6feb; }
@media (prefers-color-scheme: dark) { :root { --fg: #e6e8eb; --muted: #9aa3ad; --bg: #16181c; --soft: #22252b; --line: #353a42; --accent: #6ea0ff; } }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--fg); font: 16px/1.65 system-ui, -apple-system, "Segoe UI", sans-serif; }
main { max-width: 46rem; margin: 0 auto; padding: 3rem 1.25rem 5rem; }
h1.title { font-size: 2.1rem; line-height: 1.2; margin: 0 0 1.5rem; }
h1, h2, h3 { line-height: 1.3; margin: 1.6em 0 0.5em; }
p { margin: 0.5em 0; }
a { color: var(--accent); }
.page-link { color: var(--accent); text-decoration: none; border-bottom: 1px solid currentColor; }
.page-link.deleted { color: var(--muted); text-decoration: line-through; border: 0; }
code { font-family: ui-monospace, "JetBrains Mono", monospace; font-size: 0.9em; background: var(--soft); padding: 0.1em 0.3em; border-radius: 4px; }
pre { background: var(--soft); padding: 0.9rem 1rem; border-radius: 8px; overflow-x: auto; }
pre code { background: none; padding: 0; }
blockquote { margin: 0.8em 0; padding: 0 1rem; border-left: 3px solid var(--line); color: var(--muted); }
.callout { display: flex; gap: 0.6rem; background: var(--soft); border-radius: 8px; padding: 0.7rem 1rem; margin: 0.8em 0; }
.callout > div > :first-child { margin-top: 0; }
.callout > div > :last-child { margin-bottom: 0; }
ul.tasks { list-style: none; padding-left: 0.3rem; }
ul.tasks li { display: flex; gap: 0.5rem; align-items: baseline; }
li > p { margin: 0.15em 0; }
time.due { font-size: 0.85em; color: var(--muted); background: var(--soft); padding: 0.1em 0.45em; border-radius: 4px; white-space: nowrap; }
table { border-collapse: collapse; margin: 1em 0; }
th, td { border: 1px solid var(--line); padding: 0.35rem 0.7rem; text-align: left; vertical-align: top; }
th { background: var(--soft); }
img { max-width: 100%; border-radius: 6px; }
figure { margin: 1em 0; }
hr { border: 0; border-top: 1px solid var(--line); margin: 2em 0; }
details { margin: 0.6em 0; }
summary { cursor: pointer; }
nav ul { list-style: none; padding-left: 1.2rem; }
nav > ul { padding-left: 0; }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::LinkedPage;

    struct Ctx;

    impl LinkContext for Ctx {
        fn page(&self, id: &str) -> Option<LinkedPage> {
            (id == "p1").then(|| LinkedPage {
                title: "Gear <list>".into(),
                wiki: "Gear list".into(),
                href: Some("Gear%20list.html".into()),
            })
        }

        fn image_src(&self, attachment: &str) -> String {
            format!("_attachments/{attachment}.png")
        }
    }

    #[test]
    fn every_special_character_is_escaped() {
        assert_eq!(escape("<b>&\"'"), "&lt;b&gt;&amp;&quot;&#39;");
    }

    #[test]
    fn renders_blocks_with_escaping() {
        let html = render_blocks(
            &[
                Block::Paragraph(vec![
                    Inline::text("a < b & "),
                    Inline::Text(
                        "bold link".into(),
                        Marks {
                            bold: true,
                            link: Some("https://example.com/?a=1&b=2".into()),
                            ..Marks::default()
                        },
                    ),
                    Inline::HardBreak,
                    Inline::PageLink("p1".into()),
                    Inline::PageLink("gone".into()),
                ]),
                Block::TaskList(vec![crate::blocks::TaskItem {
                    checked: true,
                    content: vec![Block::Paragraph(vec![
                        Inline::text("done "),
                        Inline::DueDate("2026-10-05\"".into()),
                    ])],
                }]),
                Block::CodeBlock(Some("js".into()), "x < 1\n".into()),
            ],
            &Ctx,
        );
        assert_eq!(
            html,
            "<p>a &lt; b &amp; <a href=\"https://example.com/?a=1&amp;b=2\"><strong>bold link</strong></a><br>\
             <a class=\"page-link\" href=\"Gear%20list.html\">Gear &lt;list&gt;</a>\
             <span class=\"page-link deleted\">Deleted page</span></p>\n\
             <ul class=\"tasks\">\n<li><input type=\"checkbox\" disabled checked><div><p>done <time class=\"due\" datetime=\"2026-10-05&quot;\">2026-10-05&quot;</time></p></div></li>\n</ul>\n\
             <pre><code class=\"language-js\">x &lt; 1</code></pre>\n"
        );
    }

    #[test]
    fn unsafe_links_lose_their_href() {
        let link = |href: &str| {
            render_inline(
                &[Inline::Text(
                    "x".into(),
                    Marks {
                        link: Some(href.into()),
                        ..Marks::default()
                    },
                )],
                &Ctx,
            )
        };
        assert_eq!(link("javascript:alert(1)"), "x");
        assert_eq!(link(" JavaScript:alert(1)"), "x");
        assert_eq!(link("data:text/html,hi"), "x");
        assert_eq!(
            link("notes/page.html#top"),
            "<a href=\"notes/page.html#top\">x</a>"
        );
        assert_eq!(link("mailto:a@b.c"), "<a href=\"mailto:a@b.c\">x</a>");
    }
}
