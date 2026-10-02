use url::Url;

use crate::{Error, Result};

pub fn normalize_server(input: &str) -> Result<String> {
    let input = input.trim();
    if input.is_empty() {
        return Err(Error::BadAddress(
            "Type the address of your Folio server.".into(),
        ));
    }
    let with_scheme = if input.contains("://") {
        input.to_owned()
    } else if is_local(input) {
        format!("http://{input}")
    } else {
        format!("https://{input}")
    };
    let mut url = Url::parse(&with_scheme)
        .map_err(|_| Error::BadAddress(format!("“{input}” doesn't look like a server address.")))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(Error::BadAddress(format!(
            "“{input}” doesn't look like a server address."
        )));
    }
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    let mut path = url.path().trim_end_matches('/').to_owned();
    for suffix in ["/api/v1", "/api"] {
        if let Some(stripped) = path.strip_suffix(suffix) {
            path = stripped.to_owned();
        }
    }
    if let Some(at) = path.find("/invite/") {
        path.truncate(at);
    }
    url.set_path(&path);
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

pub fn parse_invite(link: &str) -> Option<(String, String)> {
    let link = link.trim();
    let at = link.rfind("/invite/")?;
    let code = link[at + "/invite/".len()..]
        .split(['?', '#', '/'])
        .next()
        .unwrap_or_default();
    if code.is_empty() || code.len() > 128 || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let server = normalize_server(&link[..at]).ok()?;
    Some((server, code.to_owned()))
}

pub fn websocket_url(server: &str) -> Result<String> {
    let mut url = Url::parse(server).map_err(|e| Error::BadAddress(e.to_string()))?;
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme)
        .map_err(|_| Error::BadAddress(server.to_owned()))?;
    let path = format!(
        "{}{}",
        url.path().trim_end_matches('/'),
        folio_protocol::SYNC_PATH
    );
    url.set_path(&path);
    Ok(url.to_string())
}

fn is_local(input: &str) -> bool {
    let host = input
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit_once(':')
        .map_or(input, |(host, port)| {
            if port.bytes().all(|b| b.is_ascii_digit()) {
                host
            } else {
                input
            }
        });
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
        || host.ends_with(".local")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_get_a_scheme_and_lose_the_noise() {
        for (input, want) in [
            ("notes.example.com", "https://notes.example.com"),
            (
                "  https://notes.example.com/  ",
                "https://notes.example.com",
            ),
            ("notes.example.com/api/v1", "https://notes.example.com"),
            ("https://example.com/folio/", "https://example.com/folio"),
            ("localhost:8080", "http://localhost:8080"),
            ("127.0.0.1:8080", "http://127.0.0.1:8080"),
            ("192.168.1.20:8080", "http://192.168.1.20:8080"),
            ("http://notes.example.com", "http://notes.example.com"),
            (
                "https://ann:pw@notes.example.com/?x=1#y",
                "https://notes.example.com",
            ),
            (
                "https://notes.example.com/invite/abc123",
                "https://notes.example.com",
            ),
        ] {
            assert_eq!(normalize_server(input).unwrap(), want, "{input}");
        }
        for bad in [
            "",
            "   ",
            "ftp://notes.example.com",
            "https://",
            "http:// spaces .com",
        ] {
            assert!(normalize_server(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn invite_links_split_into_server_and_code() {
        assert_eq!(
            parse_invite("https://notes.example.com/invite/0a1b2c3d4e5f"),
            Some(("https://notes.example.com".into(), "0a1b2c3d4e5f".into()))
        );
        assert_eq!(
            parse_invite(" http://localhost:8080/folio/invite/abc?utm=x "),
            Some(("http://localhost:8080/folio".into(), "abc".into()))
        );
        assert_eq!(
            parse_invite("notes.example.com/invite/abc"),
            Some(("https://notes.example.com".into(), "abc".into()))
        );
        for bad in [
            "https://notes.example.com",
            "https://notes.example.com/invite/",
            "https://notes.example.com/invite/a-b",
            "just text",
        ] {
            assert_eq!(parse_invite(bad), None, "{bad}");
        }
    }

    #[test]
    fn websocket_urls_follow_the_scheme() {
        assert_eq!(
            websocket_url("https://notes.example.com").unwrap(),
            "wss://notes.example.com/api/v1/sync"
        );
        assert_eq!(
            websocket_url("http://localhost:8080/folio").unwrap(),
            "ws://localhost:8080/folio/api/v1/sync"
        );
    }
}
