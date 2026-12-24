use std::net::Ipv4Addr;

use url::Url;

use crate::{Error, Result};

const PIN_MARK: &str = "#pin=";
const PIN_LEN: usize = 64;

pub fn is_pin(text: &str) -> bool {
    text.len() == PIN_LEN && text.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn split_pin(server: &str) -> (&str, Option<&str>) {
    match server.split_once(PIN_MARK) {
        Some((base, pin)) if is_pin(pin) => (base, Some(pin)),
        _ => (server.split('#').next().unwrap_or(server), None),
    }
}

fn take_pin(input: &str) -> (&str, Option<String>) {
    let Some((before, fragment)) = input.split_once('#') else {
        return (input, None);
    };
    let pin = fragment
        .split('&')
        .find_map(|part| part.strip_prefix("pin="))
        .map(str::trim)
        .filter(|pin| is_pin(pin))
        .map(str::to_ascii_lowercase);
    (before, pin)
}

pub fn normalize_server(input: &str) -> Result<String> {
    let (input, pin) = take_pin(input.trim());
    let input = input.trim();
    if input.is_empty() {
        return Err(Error::BadAddress(
            "Type the address of your Folio server.".into(),
        ));
    }
    let with_scheme = if input.contains("://") {
        input.to_owned()
    } else if pin.is_none() && is_local(input) {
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
    if pin.is_some() && url.scheme() != "https" {
        return Err(Error::BadAddress(
            "An address with a certificate fingerprint (#pin=…) has to start with https://.".into(),
        ));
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
    let base = url.as_str().trim_end_matches('/').to_owned();
    Ok(match pin {
        Some(pin) => format!("{base}{PIN_MARK}{pin}"),
        None => base,
    })
}

pub fn parse_invite(link: &str) -> Option<(String, String)> {
    let (link, pin) = take_pin(link.trim());
    let at = link.rfind("/invite/")?;
    let code = link[at + "/invite/".len()..]
        .split(['?', '#', '/'])
        .next()
        .unwrap_or_default();
    if code.is_empty() || code.len() > 128 || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let server = match pin {
        Some(pin) => normalize_server(&format!("{}{PIN_MARK}{pin}", &link[..at])),
        None => normalize_server(&link[..at]),
    }
    .ok()?;
    Some((server, code.to_owned()))
}

pub fn websocket_url(server: &str) -> Result<String> {
    let (server, _) = split_pin(server);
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
    let authority = input.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    let host = host.to_ascii_lowercase();
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private();
    }
    host == "localhost" || host == "::1" || host.ends_with(".localhost") || host.ends_with(".local")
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

    const PIN: &str = "03d66dd08835c1ca3f128cceacd1f31ac94163096b20f445ae84285bc0832d72";

    #[test]
    fn a_pinned_address_keeps_its_fingerprint_and_uses_https() {
        let want = format!("https://192.168.1.20:8443#pin={PIN}");
        for input in [
            format!("https://192.168.1.20:8443/#pin={PIN}"),
            format!("192.168.1.20:8443#pin={PIN}"),
            format!(
                " https://192.168.1.20:8443/api/v1#pin={} ",
                PIN.to_uppercase()
            ),
        ] {
            assert_eq!(normalize_server(&input).unwrap(), want, "{input}");
        }
        assert_eq!(split_pin(&want), ("https://192.168.1.20:8443", Some(PIN)));
        assert_eq!(
            split_pin("https://notes.example.com"),
            ("https://notes.example.com", None)
        );
        assert_eq!(
            normalize_server("https://192.168.1.20:8443#pin=short").unwrap(),
            "https://192.168.1.20:8443"
        );
        assert!(normalize_server(&format!("http://192.168.1.20:8443#pin={PIN}")).is_err());
        assert_eq!(
            websocket_url(&want).unwrap(),
            "wss://192.168.1.20:8443/api/v1/sync"
        );
    }

    #[test]
    fn pinned_invite_links_carry_the_fingerprint_to_the_server() {
        assert_eq!(
            parse_invite(&format!(
                "https://192.168.1.20:8443/invite/abc123#pin={PIN}"
            )),
            Some((
                format!("https://192.168.1.20:8443#pin={PIN}"),
                "abc123".into()
            ))
        );
    }

    #[test]
    fn every_private_range_counts_as_local() {
        for host in [
            "172.16.0.5:8080",
            "172.31.255.1",
            "10.0.0.2",
            "192.168.0.9",
            "192.168.0.9/folio",
            "127.0.0.1:8080/folio",
            "[::1]:8080",
            "Localhost:8080",
            "nas.local/folio",
        ] {
            assert!(is_local(host), "{host}");
        }
        for host in [
            "172.15.0.1",
            "172.32.0.1",
            "172.example.com",
            "10.example.com",
            "127.0.0.1.example.com",
            "192.168.example.com",
            "example.com/localhost",
        ] {
            assert!(!is_local(host), "{host}");
        }
    }
}
