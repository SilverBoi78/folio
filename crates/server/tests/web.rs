mod common;

use common::{PASSWORD, TestServer};
use folio_server::Config;
use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use serde_json::{Value, json};

fn api(server: &TestServer, method: Method, path: &str) -> RequestBuilder {
    Client::new().request(method, server.url(&format!("/api/v1{path}")))
}

async fn sign_in(server: &TestServer) -> Response {
    api(server, Method::POST, "/login")
        .header("folio-session", "cookie")
        .json(&json!({"username": "ann", "password": PASSWORD, "device": "Firefox"}))
        .send()
        .await
        .unwrap()
}

fn cookie_of(response: &Response) -> String {
    let set = response.headers()["set-cookie"].to_str().unwrap();
    set.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn browsers_sign_in_with_a_cookie_scripts_cannot_read() {
    let server = TestServer::start().await;
    server.user("ann");
    let response = sign_in(&server).await;
    assert_eq!(response.status(), 200);
    let set = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .to_owned();
    for part in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(set.contains(part), "{set}");
    }
    assert!(!set.contains("Secure"), "plain HTTP on localhost: {set}");
    let cookie = cookie_of(&response);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["token"], "", "the page never sees the token");

    let me = api(&server, Method::GET, "/me")
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(me.status(), 200);
    assert_eq!(me.headers()["cache-control"], "no-store");

    let create = |origin: Option<String>| {
        let mut request = api(&server, Method::POST, "/workspaces")
            .header("cookie", &cookie)
            .json(&json!({"name": "Mine"}));
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        request.send()
    };
    let refused = create(Some("https://evil.example".into())).await.unwrap();
    assert_eq!(refused.status(), StatusCode::FORBIDDEN);
    assert_eq!(create(None).await.unwrap().status(), StatusCode::FORBIDDEN);
    let ours = create(Some(format!("http://{}", server.addr)))
        .await
        .unwrap();
    assert_eq!(ours.status(), StatusCode::CREATED);

    let socket = |origin: &str| {
        api(&server, Method::GET, "/sync")
            .header("cookie", &cookie)
            .header("origin", origin.to_owned())
            .header("connection", "upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
            .send()
    };
    let other = socket("https://evil.example").await.unwrap();
    assert_eq!(other.status(), StatusCode::FORBIDDEN);
    let own = socket(&format!("http://{}", server.addr)).await.unwrap();
    assert_eq!(own.status(), StatusCode::SWITCHING_PROTOCOLS);

    let out = api(&server, Method::POST, "/logout")
        .header("cookie", &cookie)
        .header("origin", format!("http://{}", server.addr))
        .send()
        .await
        .unwrap();
    assert_eq!(out.status(), 204);
    assert!(
        out.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let after = api(&server, Method::GET, "/me")
        .header("cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(after.status(), 401);
}

#[tokio::test]
async fn over_https_the_cookie_is_tied_to_this_host() {
    let server = TestServer::start_with(Config {
        public_url: Some("https://notes.example.com".into()),
        ..Config::default()
    })
    .await;
    server.user("ann");
    let set = sign_in(&server).await.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .to_owned();
    assert!(
        set.starts_with("__Host-folio=") && set.contains("Secure"),
        "{set}"
    );
}

#[tokio::test]
async fn guessing_many_usernames_from_one_address_is_slowed_down() {
    let server = TestServer::start().await;
    server.user("ann");
    let guess = |n: usize, from: &'static str| {
        api(&server, Method::POST, "/login")
            .header("x-forwarded-for", from)
            .json(&json!({"username": format!("someone{n}"), "password": "a wrong guess"}))
            .send()
    };
    for n in 0..50 {
        assert_eq!(guess(n, "203.0.113.7").await.unwrap().status(), 401);
    }
    assert_eq!(guess(99, "203.0.113.7").await.unwrap().status(), 429);
    assert_eq!(guess(99, "203.0.113.8").await.unwrap().status(), 401);
}

#[tokio::test]
async fn the_web_app_can_be_turned_off() {
    let server = TestServer::start_with(Config {
        web: false,
        ..Config::default()
    })
    .await;
    let page = reqwest::get(server.url("/")).await.unwrap();
    assert_eq!(page.status(), 200);
    assert!(
        page.text()
            .await
            .unwrap()
            .contains("This is a Folio server")
    );
    let missing = reqwest::get(server.url("/api/v1/nope")).await.unwrap();
    assert_eq!(missing.status(), 404);
}
