mod common;

use common::{PASSWORD, TestServer};
use folio_protocol::api::Role;
use folio_server::people;
use reqwest::Method;
use serde_json::{Value, json};

async fn login(server: &TestServer, username: &str, password: &str) -> (u16, Value) {
    let (status, body) = server
        .api(
            Method::POST,
            "/login",
            None,
            Some(json!({"username": username, "password": password, "device": "Laptop"})),
        )
        .await;
    (status.as_u16(), body)
}

fn code_of(body: &Value) -> String {
    let url = body["url"].as_str().unwrap();
    url.rsplit('/').next().unwrap().to_owned()
}

fn make_admin(server: &TestServer, username: &str) {
    server
        .state
        .db
        .with(|c| people::set_admin(c, username, true))
        .unwrap();
}

#[tokio::test]
async fn a_device_link_signs_in_once_without_a_password() {
    let server = TestServer::start().await;
    let (_, ann) = server.user("ann");
    let (status, link) = server
        .api(Method::POST, "/me/device-link", Some(&ann), None)
        .await;
    assert_eq!(status, 201, "{link}");
    let code = code_of(&link);

    let (status, info) = server
        .api(Method::GET, &format!("/invites/{code}"), None, None)
        .await;
    assert_eq!(status, 200);
    assert_eq!(info["kind"], "device");
    assert_eq!(info["user"]["username"], "ann");

    let accept = format!("/invites/{code}/accept");
    let (status, body) = server
        .api(
            Method::POST,
            &accept,
            None,
            Some(json!({"device": "Phone"})),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    let phone = body["session"]["token"].as_str().unwrap().to_owned();
    let (_, me) = server.api(Method::GET, "/me", Some(&phone), None).await;
    assert_eq!(me["user"]["username"], "ann");

    let (status, _) = server
        .api(Method::POST, &accept, None, Some(json!({})))
        .await;
    assert_eq!(status, 404, "a link works once");

    let (_, devices) = server
        .api(Method::GET, "/me/devices", Some(&ann), None)
        .await;
    let devices = devices.as_array().unwrap().clone();
    assert_eq!(devices.len(), 2);
    let other = devices.iter().find(|d| d["current"] == false).unwrap();
    assert_eq!(other["name"], "Phone");

    let (_, bob) = server.user("bob");
    let path = format!("/me/devices/{}", other["id"].as_str().unwrap());
    server.api(Method::DELETE, &path, Some(&bob), None).await;
    assert_eq!(
        server.api(Method::GET, "/me", Some(&phone), None).await.0,
        200,
        "nobody can sign out someone else's device"
    );
    let (status, _) = server.api(Method::DELETE, &path, Some(&ann), None).await;
    assert_eq!(status, 204);
    assert_eq!(
        server.api(Method::GET, "/me", Some(&phone), None).await.0,
        401
    );
}

#[tokio::test]
async fn links_expire() {
    let server = TestServer::start().await;
    let (_, ann) = server.user("ann");
    let (_, link) = server
        .api(Method::POST, "/me/device-link", Some(&ann), None)
        .await;
    server
        .state
        .db
        .with(|c| c.execute("UPDATE passes SET expires_at = 1", []))
        .unwrap();
    let path = format!("/invites/{}", code_of(&link));
    assert_eq!(server.api(Method::GET, &path, None, None).await.0, 404);
    let (status, _) = server
        .api(
            Method::POST,
            &format!("{path}/accept"),
            None,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn changing_the_password_needs_the_old_one_and_signs_out_other_devices() {
    let server = TestServer::start().await;
    server.user("ann");
    let (_, here) = login(&server, "ann", PASSWORD).await;
    let (_, there) = login(&server, "ann", PASSWORD).await;
    let here = here["token"].as_str().unwrap().to_owned();
    let there = there["token"].as_str().unwrap().to_owned();
    let change = |current: &str, password: &str| {
        let body = json!({"current": current, "password": password});
        server.api(Method::POST, "/me/password", Some(&here), Some(body))
    };

    let (status, body) = change("not it at all", "a new password").await;
    assert_eq!(status, 403);
    assert_eq!(body["error"], "wrong-password");
    let (status, body) = change(PASSWORD, "short").await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "weak-password");
    let (status, _) = change(PASSWORD, "a new password").await;
    assert_eq!(status, 204);

    assert_eq!(
        server.api(Method::GET, "/me", Some(&here), None).await.0,
        200
    );
    assert_eq!(
        server.api(Method::GET, "/me", Some(&there), None).await.0,
        401
    );
    assert_eq!(login(&server, "ann", PASSWORD).await.0, 401);
    assert_eq!(login(&server, "ann", "a new password").await.0, 200);
}

#[tokio::test]
async fn admins_see_people_and_make_reset_links() {
    let server = TestServer::start().await;
    let (ann_id, ann) = server.user("ann");
    let (bob_id, bob) = server.user("bob");
    make_admin(&server, "ann");

    let (_, me) = server.api(Method::GET, "/me", Some(&ann), None).await;
    assert_eq!(me["admin"], true);
    for (method, path) in [
        (Method::GET, "/people".to_owned()),
        (Method::POST, "/people/invites".to_owned()),
        (Method::POST, format!("/people/{bob_id}/reset")),
        (Method::DELETE, format!("/people/{ann_id}")),
    ] {
        let (status, _) = server.api(method, &path, Some(&bob), None).await;
        assert_eq!(status, 403, "{path}");
    }

    let (_, people) = server.api(Method::GET, "/people", Some(&ann), None).await;
    assert_eq!(people.as_array().unwrap().len(), 2);

    let reset = format!("/people/{bob_id}/reset");
    let (_, old) = server.api(Method::POST, &reset, Some(&ann), None).await;
    let (status, link) = server.api(Method::POST, &reset, Some(&ann), None).await;
    assert_eq!(status, 201);
    let path = |body: &Value| format!("/invites/{}", code_of(body));
    assert_eq!(
        server.api(Method::GET, &path(&old), None, None).await.0,
        404,
        "a newer link replaces the old one"
    );
    let accept = format!("{}/accept", path(&link));
    let (status, body) = server
        .api(Method::POST, &accept, None, Some(json!({})))
        .await;
    assert_eq!(status, 400);
    assert_eq!(body["error"], "password-needed");
    let (status, body) = server
        .api(
            Method::POST,
            &accept,
            None,
            Some(json!({"password": "bobs new one"})),
        )
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        server.api(Method::GET, "/me", Some(&bob), None).await.0,
        401,
        "a reset signs the old devices out"
    );
    assert_eq!(login(&server, "bob", "bobs new one").await.0, 200);

    let (status, invite) = server
        .api(Method::POST, "/people/invites", Some(&ann), None)
        .await;
    assert_eq!(status, 201);
    let (status, body) = server
        .api(
            Method::POST,
            &format!("{}/accept", path(&invite)),
            None,
            Some(json!({"account": {"username": "cara", "password": "long enough"}})),
        )
        .await;
    assert_eq!(status, 200, "{body}");
}

#[tokio::test]
async fn deleting_accounts_never_strands_other_people() {
    let server = TestServer::start().await;
    let (ann_id, ann) = server.user("ann");
    let (bob_id, bob) = server.user("bob");
    make_admin(&server, "ann");
    let shared = server.workspace(&bob_id, &[(&ann_id, Role::Editor)]);
    let alone = server.workspace(&bob_id, &[]);

    let remove_bob = format!("/people/{bob_id}");
    let (status, body) = server
        .api(Method::DELETE, &remove_bob, Some(&ann), None)
        .await;
    assert_eq!(status, 409);
    assert_eq!(body["error"], "last-owner");
    assert!(body["message"].as_str().unwrap().contains("Shared"));

    let (status, body) = server
        .api(
            Method::DELETE,
            "/me",
            Some(&ann),
            Some(json!({"password": PASSWORD})),
        )
        .await;
    assert_eq!(status, 409);
    assert_eq!(body["error"], "last-admin");
    let (status, _) = server
        .api(
            Method::PATCH,
            &format!("/people/{ann_id}"),
            Some(&ann),
            Some(json!({"admin": false})),
        )
        .await;
    assert_eq!(status, 409, "the last admin can't step down");

    let promote = format!("/workspaces/{shared}/members/{ann_id}");
    let (status, _) = server
        .api(
            Method::PATCH,
            &promote,
            Some(&bob),
            Some(json!({"role": "owner"})),
        )
        .await;
    assert_eq!(status, 204);
    let (status, _) = server
        .api(
            Method::DELETE,
            "/me",
            Some(&bob),
            Some(json!({"password": "not it at all"})),
        )
        .await;
    assert_eq!(status, 403);
    let (status, body) = server
        .api(
            Method::DELETE,
            "/me",
            Some(&bob),
            Some(json!({"password": PASSWORD})),
        )
        .await;
    assert_eq!(status, 204, "{body}");
    assert_eq!(
        server.api(Method::GET, "/me", Some(&bob), None).await.0,
        401
    );
    let left: Vec<String> = server
        .state
        .db
        .with(|c| {
            c.prepare("SELECT id FROM workspaces")?
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()
        })
        .unwrap();
    assert_eq!(left, [shared]);
    assert!(!left.contains(&alone));
}

#[tokio::test]
async fn the_link_page_opens_the_app() {
    let server = TestServer::start().await;
    let (_, ann) = server.user("ann");
    let (_, link) = server
        .api(Method::POST, "/me/device-link", Some(&ann), None)
        .await;
    let page = reqwest::get(server.url(&format!("/invite/{}", code_of(&link))))
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains("folio://open?link=http%3A%2F%2F"), "{page}");
    assert!(page.contains("Sign in to Folio as ann"));
}
