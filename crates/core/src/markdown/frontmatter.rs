use std::sync::Arc;

use yrs::Any;
use yrs::any::Number;

pub type Entries = Vec<(String, Any)>;

pub fn split(text: &str) -> (Option<&str>, &str) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(rest) = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
    else {
        return (None, text);
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        let trimmed = line.trim_end();
        if trimmed == "---" || trimmed == "..." {
            return (Some(&rest[..at]), &rest[at + line.len()..]);
        }
        at += line.len();
    }
    (None, text)
}

pub fn parse(yaml: &str) -> Entries {
    let lines: Vec<&str> = yaml.lines().collect();
    let mut entries = Entries::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if line.trim().is_empty()
            || line.trim_start().starts_with('#')
            || line.starts_with([' ', '\t'])
        {
            continue;
        }
        let Some((key, value)) = split_key(line) else {
            continue;
        };
        let value = value.trim();
        let block_end = (i..lines.len())
            .find(|&j| {
                let l = lines[j];
                !l.trim().is_empty()
                    && !l.starts_with([' ', '\t'])
                    && !l.starts_with("- ")
                    && l != "-"
            })
            .unwrap_or(lines.len());
        let block = &lines[i..block_end];
        let parsed = if value.is_empty() {
            i = block_end;
            parse_block(block)
        } else if let Some(style) = value.strip_prefix(['|', '>']) {
            i = block_end;
            Any::from(block_scalar(block, value.starts_with('|'), style))
        } else if value.starts_with('[') {
            let mut flow = value.to_owned();
            while !flow.trim_end().ends_with(']') && i < block_end {
                flow.push(' ');
                flow.push_str(lines[i].trim());
                i += 1;
            }
            parse_flow_sequence(&flow).unwrap_or_else(|| Any::from(flow))
        } else {
            scalar(value)
        };
        entries.retain(|(k, _)| *k != key);
        entries.push((key, parsed));
    }
    entries
}

fn split_key(line: &str) -> Option<(String, &str)> {
    let (key, rest) = if let Some(quote @ ('"' | '\'')) = line.chars().next() {
        let close = line[1..].find(quote)? + 1;
        let rest = line[close + 1..].trim_start().strip_prefix(':')?;
        (line[1..close].to_owned(), rest)
    } else {
        let at = line
            .match_indices(':')
            .map(|(at, _)| at)
            .find(|&at| line[at + 1..].is_empty() || line[at + 1..].starts_with([' ', '\t']))?;
        (line[..at].trim().to_owned(), &line[at + 1..])
    };
    (!key.is_empty()).then_some((key, rest))
}

fn parse_block(block: &[&str]) -> Any {
    let items: Vec<&str> = block
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if items.is_empty() {
        return Any::Null;
    }
    if items.iter().all(|l| *l == "-" || l.starts_with("- ")) {
        let values: Vec<Any> = items
            .iter()
            .map(|l| scalar(l.strip_prefix('-').unwrap_or_default().trim()))
            .collect();
        return Any::Array(Arc::from(values));
    }
    Any::from(block.join("\n"))
}

fn block_scalar(block: &[&str], literal: bool, style: &str) -> String {
    let indent = block
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let lines: Vec<&str> = block
        .iter()
        .map(|l| if l.len() >= indent { &l[indent..] } else { "" })
        .collect();
    let mut text = if literal {
        lines.join("\n")
    } else {
        lines.join(" ")
    };
    let keep = style.contains('+');
    let strip = style.contains('-');
    if !keep {
        text = text.trim_end().to_owned();
        if !strip && !text.is_empty() {
            text.push('\n');
        }
    }
    text
}

fn parse_flow_sequence(flow: &str) -> Option<Any> {
    let inner = flow.trim().strip_prefix('[')?.strip_suffix(']')?;
    let mut items = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for c in inner.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => {
                quote = None;
                current.push(c);
            }
            (Some(_), _) => current.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                current.push(c);
            }
            (None, '[' | '{') => return None,
            (None, ',') => items.push(std::mem::take(&mut current)),
            (None, _) => current.push(c),
        }
    }
    if !current.trim().is_empty() || !items.is_empty() {
        items.push(current);
    }
    let values: Vec<Any> = items.iter().map(|s| scalar(s.trim())).collect();
    Some(Any::Array(Arc::from(values)))
}

fn scalar(raw: &str) -> Any {
    if let Some(inner) = raw.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        return Any::from(unescape_double(inner));
    }
    if let Some(inner) = raw.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return Any::from(inner.replace("''", "'"));
    }
    let plain = match raw.find(" #") {
        Some(at) => raw[..at].trim_end(),
        None => raw,
    };
    match plain {
        "" | "~" | "null" | "Null" | "NULL" => Any::Null,
        "true" | "True" | "TRUE" => Any::Bool(true),
        "false" | "False" | "FALSE" => Any::Bool(false),
        _ => match parse_number(plain) {
            Some(n) => n,
            None => Any::from(plain),
        },
    }
}

fn parse_number(s: &str) -> Option<Any> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = match digits.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (digits, None),
    };
    let canonical_int = !int.is_empty()
        && int.bytes().all(|b| b.is_ascii_digit())
        && (int == "0" || !int.starts_with('0'));
    let canonical_frac =
        frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()));
    if !canonical_int || !canonical_frac || int.len() > 15 {
        return None;
    }
    if frac.is_none() {
        return s.parse::<i64>().ok().map(|n| Any::Number(Number::Int(n)));
    }
    s.parse::<f64>().ok().map(|n| Any::Number(Number::Float(n)))
}

fn unescape_double(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    out.push(c);
                }
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

pub fn write(entries: &[(String, Any)]) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let mut out = String::from("---\n");
    for (key, value) in entries {
        out.push_str(&format_scalar_str(key));
        out.push(':');
        match value {
            Any::Null | Any::Undefined => {}
            Any::Array(items) if items.is_empty() => out.push_str(" []"),
            Any::Array(items) => {
                for item in items.iter() {
                    out.push_str("\n  - ");
                    out.push_str(&format_value(item));
                }
            }
            other => {
                out.push(' ');
                out.push_str(&format_value(other));
            }
        }
        out.push('\n');
    }
    out.push_str("---\n");
    out
}

fn format_value(value: &Any) -> String {
    match value {
        Any::Null | Any::Undefined => "null".into(),
        Any::Bool(b) => b.to_string(),
        Any::Number(n) => format_number(*n),
        Any::String(s) => format_scalar_str(s),
        Any::Buffer(_) => "null".into(),
        Any::Array(items) => {
            let parts: Vec<String> = items.iter().map(format_value).collect();
            format!("[{}]", parts.join(", "))
        }
        Any::Map(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let parts: Vec<String> = keys
                .into_iter()
                .map(|k| format!("{}: {}", quote(k), format_value(&map[k])))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

pub fn format_number(n: Number) -> String {
    match n {
        Number::Int(i) => i.to_string(),
        Number::Float(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 => {
            (f as i64).to_string()
        }
        Number::Float(f) if f.is_finite() => f.to_string(),
        Number::Float(_) => "null".into(),
    }
}

fn format_scalar_str(s: &str) -> String {
    if is_plain_safe(s) {
        s.to_owned()
    } else {
        quote(s)
    }
}

fn is_plain_safe(s: &str) -> bool {
    let Some(first) = s.chars().next() else {
        return false;
    };
    if s.trim() != s
        || "-?:,[]{}#&*!|>'\"%@`".contains(first)
        || s.contains(": ")
        || s.contains(" #")
        || s.ends_with(':')
        || s.chars().any(char::is_control)
    {
        return false;
    }
    !matches!(
        s.to_ascii_lowercase().as_str(),
        "~" | "null" | "true" | "false" | "yes" | "no" | "on" | "off"
    ) && parse_number(s).is_none()
        && s.parse::<f64>().is_err()
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strs(items: &[&str]) -> Any {
        Any::Array(Arc::from(
            items.iter().map(|s| Any::from(*s)).collect::<Vec<_>>(),
        ))
    }

    #[test]
    fn splits_frontmatter_from_the_body() {
        assert_eq!(split("---\na: 1\n---\nbody"), (Some("a: 1\n"), "body"));
        assert_eq!(
            split("---\r\na: 1\r\n---\r\nbody"),
            (Some("a: 1\r\n"), "body")
        );
        assert_eq!(split("\u{feff}---\n---\nbody"), (Some(""), "body"));
        assert_eq!(split("no frontmatter"), (None, "no frontmatter"));
        assert_eq!(split("---\nnever closed"), (None, "---\nnever closed"));
    }

    #[test]
    fn parses_the_yaml_obsidian_writes() {
        let yaml = "title: \"Q: 1\"\ntags:\n  - travel\n  - \"2026\"\naliases: [Trip, 'Big trip']\ncount: 3\nratio: 0.5\ndone: true\nempty:\nzip: 00501\ndate: 2026-09-21\nicon: 💡\nnote: |\n  line one\n  line two\n# a comment\nnested:\n  a: 1\n";
        let entries = parse(yaml);
        let get = |k: &str| {
            entries
                .iter()
                .find(|(key, _)| key == k)
                .map(|(_, v)| v.clone())
        };
        assert_eq!(get("title"), Some(Any::from("Q: 1")));
        assert_eq!(get("tags"), Some(strs(&["travel", "2026"])));
        assert_eq!(get("aliases"), Some(strs(&["Trip", "Big trip"])));
        assert_eq!(get("count"), Some(Any::Number(Number::Int(3))));
        assert_eq!(get("ratio"), Some(Any::Number(Number::Float(0.5))));
        assert_eq!(get("done"), Some(Any::Bool(true)));
        assert_eq!(get("empty"), Some(Any::Null));
        assert_eq!(get("zip"), Some(Any::from("00501")));
        assert_eq!(get("date"), Some(Any::from("2026-09-21")));
        assert_eq!(get("icon"), Some(Any::from("💡")));
        assert_eq!(get("note"), Some(Any::from("line one\nline two\n")));
        assert_eq!(get("nested"), Some(Any::from("  a: 1")));
    }

    #[test]
    fn written_frontmatter_parses_back() {
        let entries: Entries = vec![
            (
                "id".into(),
                Any::from("0199a0c4-0000-7000-8000-0000000000b1"),
            ),
            ("created".into(), Any::from("2026-09-21T13:33:20Z")),
            ("title".into(), Any::from("What: a \"title\"")),
            ("icon".into(), Any::from("📚")),
            ("tags".into(), strs(&["a", "true", "#x"])),
            ("empty list".into(), Any::Array(Arc::from(Vec::new()))),
            ("n".into(), Any::Number(Number::Float(2.0))),
            ("f".into(), Any::Number(Number::Float(2.5))),
            ("flag".into(), Any::Bool(false)),
            ("nothing".into(), Any::Null),
            ("numeric string".into(), Any::from("42")),
            ("multi".into(), Any::from("a\nb")),
        ];
        let text = write(&entries);
        assert!(
            text.starts_with(
                "---\nid: 0199a0c4-0000-7000-8000-0000000000b1\ncreated: 2026-09-21T13:33:20Z\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("tags:\n  - a\n  - \"true\"\n  - \"#x\"\n"),
            "{text}"
        );
        let (yaml, body) = split(&text);
        assert_eq!(body, "");
        let mut expected = entries.clone();
        expected[6].1 = Any::Number(Number::Int(2));
        assert_eq!(parse(yaml.unwrap()), expected);
    }
}
