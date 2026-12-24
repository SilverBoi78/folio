use std::io::Read;
use std::net::{IpAddr, SocketAddr};

use axum::extract::connect_info::Connected;
use axum::extract::{ConnectInfo, Request, State as Extract};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::serve::IncomingStream;
use tokio::net::TcpListener;

use crate::tls::TlsListener;
use crate::{ApiError, AppState};

include!(concat!(env!("OUT_DIR"), "/web_files.rs"));

const PAGE_POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' blob: data:; font-src 'self'; \
     connect-src 'self'; worker-src 'self'; manifest-src 'self'; base-uri 'none'; \
     form-action 'self' folio:; frame-ancestors 'none'";

pub struct File {
    path: &'static str,
    tag: &'static str,
    zipped: bool,
    bytes: &'static [u8],
}

pub fn available() -> bool {
    !FILES.is_empty()
}

#[derive(Debug, Clone, Copy)]
pub struct Peer(pub SocketAddr);

impl Connected<IncomingStream<'_, TcpListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, TcpListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

impl Connected<IncomingStream<'_, TlsListener>> for Peer {
    fn connect_info(stream: IncomingStream<'_, TlsListener>) -> Self {
        Self(*stream.remote_addr())
    }
}

pub fn caller(peer: Option<IpAddr>, headers: &HeaderMap) -> Option<IpAddr> {
    let peer = peer?.to_canonical();
    if !is_nearby(peer) {
        return Some(peer);
    }
    let forwarded = headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .next_back()
        .and_then(|last| last.trim().parse::<IpAddr>().ok());
    Some(forwarded.map_or(peer, |ip| ip.to_canonical()))
}

fn is_nearby(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
    }
}

pub async fn note_caller(mut request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<Peer>>()
        .map(|ConnectInfo(Peer(addr))| addr.ip());
    let caller = caller(peer, request.headers());
    request.extensions_mut().insert(Caller(caller));
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert(HeaderValue::from_static("nosniff"));
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response
}

#[derive(Debug, Clone, Copy)]
pub struct Caller(pub Option<IpAddr>);

pub async fn page_or_file(Extract(state): Extract<AppState>, request: Request) -> Response {
    let missing =
        || ApiError::not_found("not-found", "There's nothing at this address.").into_response();
    if !matches!(*request.method(), Method::GET | Method::HEAD)
        || request.uri().path().starts_with("/api/")
    {
        return missing();
    }
    let path = request.uri().path().trim_start_matches('/');
    if !state.config.web || !available() {
        return if path.is_empty() {
            greeting().into_response()
        } else {
            missing()
        };
    }
    match find(if path.is_empty() { "index.html" } else { path }) {
        Some(file) => send(file, request.headers()),
        None => missing(),
    }
}

pub fn index(headers: &HeaderMap) -> Option<Response> {
    find("index.html").map(|file| send(file, headers))
}

fn find(path: &str) -> Option<&'static File> {
    FILES.iter().find(|file| file.path == path)
}

fn greeting() -> Html<&'static str> {
    Html(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\"><title>Folio</title>\
         <body style=\"font:16px/1.5 system-ui;max-width:32rem;margin:15vh auto;padding:0 16px\">\
         <h1 style=\"font-size:1.4rem\">This is a Folio server</h1>\
         <p>Open the Folio app and add this address under <b>Add a server</b>.</p>",
    )
}

fn send(file: &'static File, request: &HeaderMap) -> Response {
    let is_page = file.path.ends_with(".html");
    let mut headers = HeaderMap::new();
    let mut set = |name, value| headers.insert(name, HeaderValue::from_static(value));
    set(header::CONTENT_TYPE, content_type(file.path));
    set(header::ETAG, file.tag);
    set(
        header::CACHE_CONTROL,
        if file.path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        },
    );
    if is_page {
        set(header::CONTENT_SECURITY_POLICY, PAGE_POLICY);
        set(header::REFERRER_POLICY, "no-referrer");
        set(header::X_FRAME_OPTIONS, "DENY");
    }
    let known = request
        .get(header::IF_NONE_MATCH)
        .is_some_and(|tags| tags.to_str().is_ok_and(|tags| tags.contains(file.tag)));
    if known {
        return (StatusCode::NOT_MODIFIED, headers).into_response();
    }
    if !file.zipped {
        return (headers, file.bytes).into_response();
    }
    headers.insert(header::VARY, HeaderValue::from_static("accept-encoding"));
    let takes_gzip = request
        .get(header::ACCEPT_ENCODING)
        .is_some_and(|v| v.to_str().is_ok_and(|v| v.contains("gzip")));
    if takes_gzip {
        headers.insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        return (headers, file.bytes).into_response();
    }
    let mut plain = Vec::new();
    match flate2::read::GzDecoder::new(file.bytes).read_to_end(&mut plain) {
        Ok(_) => (headers, plain).into_response(),
        Err(e) => {
            tracing::error!("could not unpack {}: {e}", file.path);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "webmanifest" | "json" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_proxy_nearby_may_say_who_is_calling() {
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-forwarded-for",
            HeaderValue::from_static("1.2.3.4, 203.0.113.7"),
        );
        let ip = |s: &str| Some(s.parse::<IpAddr>().unwrap());
        assert_eq!(caller(ip("172.18.0.2"), &headers), ip("203.0.113.7"));
        assert_eq!(caller(ip("::ffff:127.0.0.1"), &headers), ip("203.0.113.7"));
        assert_eq!(caller(ip("198.51.100.5"), &headers), ip("198.51.100.5"));
        assert_eq!(caller(ip("127.0.0.1"), &HeaderMap::new()), ip("127.0.0.1"));
        assert_eq!(caller(None, &headers), None);
    }
}
