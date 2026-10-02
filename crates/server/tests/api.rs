mod common;

use common::{PASSWORD, TestServer};
use folio_protocol::api::Role;
use folio_server::Config;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nnot really a png, but the header is right";

fn hash(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

#[tokio::test]
async fn server_info_and_unknown_routes() {
    let server = TestServer::start().await;
    let (status, info) = server.api(Method::GET, "/server", None, None).await;
    assert_eq!(status, 200);
    assert_eq!(info["name"], "folio");
    assert_eq!(info["protocol"], folio_protocol::PROTOCOL_VERSION);
    assert_eq!(info["open_signup"], false);

    let (status, body) = server.api(Method::GET, "/nothing-here", None, None).await;
    assert_eq!(status, 404);
    assert_eq!(body["error"], "not-found");
}

#[tokio::test]
async fn login_logout_and_me() {
    let server = TestServer::start().await;
    server.user("ann");

    let (status, body) = server
        .api(
            Method::POST,
            "/login",
            None,
            Some(json!({"username": " ANN ", "password": PASSWORD, "device": "Laptop"})),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let token = body["token"].as_str().unwrap().to_owned();
    assert_eq!(body["user"]["username"], "ann");

    let (status, me) = server.api(Method::GET, "/me", Some(&token), None).await;
    assert_eq!(status, 200);
    assert_eq!(me["user"]["username"], "ann");
    assert_eq!(me["workspaces"], json!([]));

    for (username, password) in [("ann", "wrong password"), ("nobody", PASSWORD)] {
        let (status, body) = server
            .api(
                Method::POST,
                "/login",
                None,
                Some(json!({"username": username, "password": password})),
            )
            .await;
        assert_eq!(status, 401);
        assert_eq!(
            body["error"], "wrong-login",
            "unknown users look the same as wrong passwords"
        );
    }

    let (status, _) = server
        .api(Method::POST, "/logout", Some(&token), None)
        .await;
    assert_eq!(status, 204);
    let (status, body) = server.api(Method::GET, "/me", Some(&token), None).await;
    assert_eq!(status, 401);
    assert_eq!(body["error"], "unauthorized");
    let (status, _) = server.api(Method::GET, "/me", None, None).await;
    assert_eq!(status, 401);

    let (status, body) = server
        .api(
            Method::POST,
            "/login",
            None,
            Some(json!({"username": "ann"})),
        )
        .await;
    assert_eq!(status, 422);
    assert_eq!(body["error"], "bad-request");
}

#[tokio::test]
async fn repeated_wrong_passwords_are_slowed_down() {
    let server = TestServer::start().await;
    server.user("ann");
    let attempt = || {
        server.api(
            Method::POST,
            "/login",
            None,
            Some(json!({"username": "ann", "password": "guess guess"})),
        )
    };
    for _ in 0..10 {
        assert_eq!(attempt().await.0, 401);
    }
    let (status, body) = attempt().await;
    assert_eq!(status, 429);
    assert_eq!(body["error"], "too-many-attempts");
    let (status, _) = server
        .api(
            Method::POST,
            "/login",
            None,
            Some(json!({"username": "ann", "password": PASSWORD})),
        )
        .await;
    assert_eq!(status, 429, "even the right password waits");
}

#[tokio::test]
async fn signup_is_closed_unless_enabled() {
    let server = TestServer::start().await;
    let account = json!({"username": "newbie", "password": "long enough"});
    let (status, _) = server
        .api(Method::POST, "/signup", None, Some(account.clone()))
        .await;
    assert_eq!(status, 403);

    let open = TestServer::start_with(Config {
        open_signup: true,
        ..Config::default()
    })
    .await;
    let (status, body) = open
        .api(Method::POST, "/signup", None, Some(account.clone()))
        .await;
    assert_eq!(status, 201, "{body}");
    assert_eq!(body["user"]["name"], "newbie");
    let token = body["token"].as_str().unwrap();
    assert_eq!(open.api(Method::GET, "/me", Some(token), None).await.0, 200);

    let (status, body) = open.api(Method::POST, "/signup", None, Some(account)).await;
    assert_eq!(status, 409);
    assert_eq!(body["error"], "username-taken");
    let (status, body) = open
        .api(
            Method::POST,
            "/signup",
            None,
            Some(json!({"username": "x y", "password": "long enough"})),
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad-username"))
    );
    let (status, body) = open
        .api(
            Method::POST,
            "/signup",
            None,
            Some(json!({"username": "shorty", "password": "short"})),
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("weak-password"))
    );
}

#[tokio::test]
async fn owners_manage_workspaces_and_members() {
    let server = TestServer::start().await;
    let (_, ann) = server.user("ann");
    let (bob_id, bob) = server.user("bob");

    let (status, ws) = server
        .api(
            Method::POST,
            "/workspaces",
            Some(&ann),
            Some(json!({"name": " Family "})),
        )
        .await;
    assert_eq!(status, 201);
    assert_eq!(ws["name"], "Family");
    assert_eq!(ws["role"], "owner");
    let id = ws["id"].as_str().unwrap().to_owned();
    let path = |rest: &str| format!("/workspaces/{id}{rest}");

    let (status, _) = server.api(Method::GET, &path(""), Some(&bob), None).await;
    assert_eq!(status, 404, "outsiders can't tell the workspace exists");

    server
        .state
        .db
        .with(|c| folio_server::workspaces::add_member(c, &id, &bob_id, Role::Editor))
        .unwrap();
    let (status, info) = server.api(Method::GET, &path(""), Some(&bob), None).await;
    assert_eq!(status, 200);
    assert_eq!(info["role"], "editor");
    assert_eq!(info["attachment_bytes"], 0);

    let (status, _) = server
        .api(
            Method::PATCH,
            &path(""),
            Some(&bob),
            Some(json!({"name": "Mine now"})),
        )
        .await;
    assert_eq!(status, 403);
    let (status, _) = server
        .api(
            Method::PATCH,
            &path(""),
            Some(&ann),
            Some(json!({"name": "Home"})),
        )
        .await;
    assert_eq!(status, 200);
    let (_, me) = server.api(Method::GET, "/me", Some(&bob), None).await;
    assert_eq!(
        me["workspaces"],
        json!([{"id": id, "name": "Home", "role": "editor"}])
    );

    let (status, members) = server
        .api(Method::GET, &path("/members"), Some(&bob), None)
        .await;
    assert_eq!(status, 200);
    let roles: Vec<(&str, &str)> = members
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["user"]["username"].as_str().unwrap(),
                m["role"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(roles, [("ann", "owner"), ("bob", "editor")]);

    let ann_id = members[0]["user"]["id"].as_str().unwrap().to_owned();
    let (status, _) = server
        .api(
            Method::PATCH,
            &path(&format!("/members/{ann_id}")),
            Some(&bob),
            Some(json!({"role": "viewer"})),
        )
        .await;
    assert_eq!(status, 403, "editors can't change roles");
    let (status, body) = server
        .api(
            Method::PATCH,
            &path(&format!("/members/{ann_id}")),
            Some(&ann),
            Some(json!({"role": "editor"})),
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::CONFLICT, Some("last-owner"))
    );
    let (status, body) = server
        .api(
            Method::DELETE,
            &path(&format!("/members/{ann_id}")),
            Some(&ann),
            None,
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::CONFLICT, Some("last-owner"))
    );

    let (status, _) = server
        .api(
            Method::PATCH,
            &path(&format!("/members/{bob_id}")),
            Some(&ann),
            Some(json!({"role": "owner"})),
        )
        .await;
    assert_eq!(status, 204);
    let (status, _) = server
        .api(
            Method::DELETE,
            &path(&format!("/members/{ann_id}")),
            Some(&ann),
            None,
        )
        .await;
    assert_eq!(status, 204, "with another owner, ann can leave");
    let (_, me) = server.api(Method::GET, "/me", Some(&ann), None).await;
    assert_eq!(me["workspaces"], json!([]));

    let (status, _) = server
        .api(Method::DELETE, &path(""), Some(&bob), None)
        .await;
    assert_eq!(status, 204);
    let (_, me) = server.api(Method::GET, "/me", Some(&bob), None).await;
    assert_eq!(me["workspaces"], json!([]));
}

#[tokio::test]
async fn invites_add_members_and_accounts() {
    let server = TestServer::start().await;
    let (ann_id, ann) = server.user("ann");
    let (_, bob) = server.user("bob");
    let ws = server.workspace(&ann_id, &[]);

    let (status, body) = server
        .api(
            Method::POST,
            &format!("/workspaces/{ws}/invites"),
            Some(&ann),
            Some(json!({"role": "owner"})),
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("bad-role"))
    );
    let (status, _) = server
        .api(
            Method::POST,
            &format!("/workspaces/{ws}/invites"),
            Some(&bob),
            Some(json!({"role": "editor"})),
        )
        .await;
    assert_eq!(status, 404);

    let (status, invite) = server
        .api(
            Method::POST,
            &format!("/workspaces/{ws}/invites"),
            Some(&ann),
            Some(json!({"role": "viewer", "uses": 2})),
        )
        .await;
    assert_eq!(status, 201, "{invite}");
    let code = invite["code"].as_str().unwrap().to_owned();
    assert_eq!(
        invite["url"],
        format!("http://{}/invite/{code}", server.addr)
    );

    let (status, info) = server
        .api(Method::GET, &format!("/invites/{code}"), None, None)
        .await;
    assert_eq!(status, 200);
    assert_eq!(info["workspace"]["id"], ws);
    assert_eq!(info["role"], "viewer");
    assert_eq!(info["invited_by"], "ann");

    let page = reqwest::get(server.url(&format!("/invite/{code}")))
        .await
        .unwrap();
    assert_eq!(page.status(), 200);
    assert!(
        page.text()
            .await
            .unwrap()
            .contains("join <strong>Shared</strong> as a viewer")
    );

    let accept = format!("/invites/{code}/accept");
    let (status, body) = server.api(Method::POST, &accept, None, None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("account-needed"))
    );

    let (status, joined) = server.api(Method::POST, &accept, Some(&bob), None).await;
    assert_eq!(status, 200, "{joined}");
    assert_eq!(joined["workspace"]["role"], "viewer");
    assert_eq!(joined["session"], Value::Null);
    let (status, again) = server.api(Method::POST, &accept, Some(&bob), None).await;
    assert_eq!(status, 200, "accepting twice is harmless and uses nothing");
    assert_eq!(again["workspace"]["role"], "viewer");

    let (status, made) = server
        .api(
            Method::POST,
            &accept,
            None,
            Some(json!({"account": {"username": "cat", "name": "Cat", "password": "long enough"}})),
        )
        .await;
    assert_eq!(status, 200, "{made}");
    let cat = made["session"]["token"].as_str().unwrap().to_owned();
    let (_, me) = server.api(Method::GET, "/me", Some(&cat), None).await;
    assert_eq!(me["user"]["name"], "Cat");
    assert_eq!(me["workspaces"][0]["role"], "viewer");

    let (_, dan) = server.user("dan");
    let (status, body) = server.api(Method::POST, &accept, Some(&dan), None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::NOT_FOUND, Some("invite-not-found")),
        "two uses, both spent"
    );
    let page = reqwest::get(server.url(&format!("/invite/{code}")))
        .await
        .unwrap();
    assert!(page.text().await.unwrap().contains("expired"));

    let (_, second) = server
        .api(
            Method::POST,
            &format!("/workspaces/{ws}/invites"),
            Some(&ann),
            Some(json!({"role": "editor", "days": 3})),
        )
        .await;
    let (status, list) = server
        .api(
            Method::GET,
            &format!("/workspaces/{ws}/invites"),
            Some(&ann),
            None,
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], second["id"]);
    assert_eq!(list[0]["created_by"]["username"], "ann");
    let (status, _) = server
        .api(
            Method::DELETE,
            &format!(
                "/workspaces/{ws}/invites/{}",
                second["id"].as_str().unwrap()
            ),
            Some(&ann),
            None,
        )
        .await;
    assert_eq!(status, 204);
    let (status, _) = server
        .api(
            Method::POST,
            &format!("/invites/{}/accept", second["code"].as_str().unwrap()),
            Some(&dan),
            None,
        )
        .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn account_only_invites_work_on_an_invite_only_server() {
    let server = TestServer::start().await;
    let (_, code, _) = server
        .state
        .db
        .with(|c| folio_server::invites::create(c, None, None, 1, 7))
        .unwrap();
    let accept = format!("/invites/{code}/accept");
    let (_, ann) = server.user("ann");
    let (status, body) = server.api(Method::POST, &accept, Some(&ann), None).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::CONFLICT, Some("already-signed-up"))
    );

    let account = json!({"account": {"username": "ann", "password": "long enough"}});
    let (status, body) = server.api(Method::POST, &accept, None, Some(account)).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::CONFLICT, Some("username-taken"))
    );

    let account = json!({"account": {"username": "eve", "password": "long enough"}});
    let (status, body) = server
        .api(Method::POST, &accept, None, Some(account.clone()))
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["workspace"], Value::Null);
    assert!(body["session"]["token"].is_string());
    let (status, _) = server.api(Method::POST, &accept, None, Some(account)).await;
    assert_eq!(status, 404, "single use");
}

#[tokio::test]
async fn attachments_are_checked_shared_per_workspace_and_limited() {
    let server = TestServer::start_with(Config {
        attachment_quota_mb: 1,
        ..Config::default()
    })
    .await;
    let (ann_id, ann) = server.user("ann");
    let (vic_id, vic) = server.user("vic");
    let (eve_id, eve) = server.user("eve");
    let ws = server.workspace(&ann_id, &[(&vic_id, Role::Viewer)]);
    let id = hash(PNG);
    let path = format!("/workspaces/{ws}/attachments/{id}");

    let res = server
        .raw(Method::PUT, &path, Some(&ann), b"different bytes".to_vec())
        .await;
    assert_eq!(res.status(), 400);
    let res = server
        .raw(
            Method::PUT,
            &format!("/workspaces/{ws}/attachments/{}", hash(b"<svg/>")),
            Some(&ann),
            b"<svg/>".to_vec(),
        )
        .await;
    assert_eq!(res.status(), 415);
    let res = server
        .raw(Method::PUT, &path, Some(&vic), PNG.to_vec())
        .await;
    assert_eq!(res.status(), 403);
    let res = server
        .raw(
            Method::PUT,
            &format!("/workspaces/{ws}/attachments/../../x"),
            Some(&ann),
            PNG.to_vec(),
        )
        .await;
    assert!(res.status().is_client_error());

    let res = server
        .raw(Method::PUT, &path, Some(&ann), PNG.to_vec())
        .await;
    assert_eq!(res.status(), 201);
    let stored: Value = res.json().await.unwrap();
    assert_eq!(stored["mime"], "image/png");
    let res = server
        .raw(Method::PUT, &path, Some(&ann), PNG.to_vec())
        .await;
    assert_eq!(res.status(), 200, "uploading again is a no-op");

    let res = server.raw(Method::GET, &path, Some(&vic), vec![]).await;
    assert_eq!(res.status(), 200);
    assert_eq!(res.headers()["content-type"], "image/png");
    assert_eq!(res.bytes().await.unwrap(), PNG);
    let res = server.raw(Method::HEAD, &path, Some(&vic), vec![]).await;
    assert_eq!(res.status(), 200);

    let res = server.raw(Method::GET, &path, Some(&eve), vec![]).await;
    assert_eq!(res.status(), 404);
    let eves = server.workspace(&eve_id, &[]);
    let res = server
        .raw(
            Method::GET,
            &format!("/workspaces/{eves}/attachments/{id}"),
            Some(&eve),
            vec![],
        )
        .await;
    assert_eq!(
        res.status(),
        404,
        "knowing a hash doesn't unlock another workspace's file"
    );
    let res = server.raw(Method::GET, &path, None, vec![]).await;
    assert_eq!(res.status(), 401);

    let mut big = b"\x89PNG\r\n\x1a\n".to_vec();
    big.resize(1024 * 1024, 7);
    let res = server
        .raw(
            Method::PUT,
            &format!("/workspaces/{ws}/attachments/{}", hash(&big)),
            Some(&ann),
            big,
        )
        .await;
    assert_eq!(res.status(), 413);
    let body: Value = res.json().await.unwrap();
    assert_eq!(body["error"], "quota-exceeded");

    let (_, info) = server
        .api(Method::GET, &format!("/workspaces/{ws}"), Some(&ann), None)
        .await;
    assert_eq!(info["attachment_bytes"], PNG.len());
    assert_eq!(info["attachment_quota"], 1024 * 1024);

    let file = server.state.attachments.file(&id).unwrap();
    assert!(file.exists());
    let (status, _) = server
        .api(
            Method::DELETE,
            &format!("/workspaces/{ws}"),
            Some(&ann),
            None,
        )
        .await;
    assert_eq!(status, 204);
    assert!(!file.exists(), "files no workspace uses are removed");

    let eves_path = format!("/workspaces/{eves}/attachments/{id}");
    let res = server
        .raw(Method::PUT, &eves_path, Some(&eve), PNG.to_vec())
        .await;
    assert_eq!(res.status(), 201);
    let ws = server.workspace(&ann_id, &[]);
    let res = server
        .raw(
            Method::PUT,
            &format!("/workspaces/{ws}/attachments/{id}"),
            Some(&ann),
            PNG.to_vec(),
        )
        .await;
    assert_eq!(res.status(), 201);
    let (status, _) = server
        .api(
            Method::DELETE,
            &format!("/workspaces/{ws}"),
            Some(&ann),
            None,
        )
        .await;
    assert_eq!(status, 204);
    assert!(file.exists(), "a file another workspace uses stays");
    let res = server
        .raw(Method::GET, &eves_path, Some(&eve), vec![])
        .await;
    assert_eq!(res.bytes().await.unwrap(), PNG);
}
