mod common;

use std::time::Duration;

use common::{SyncClient, TestServer, text_of};
use folio_protocol::api::Role;
use folio_protocol::{
    DENIED_BAD_DOC, DENIED_NOT_A_MEMBER, DENIED_READ_ONLY, DocKey, Frame, MSG_UNSUBSCRIBE, Message,
    SyncMessage,
};
use folio_server::{Config, docs};
use futures_util::{SinkExt, StreamExt};
use reqwest::Method;
use serde_json::json;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

fn word(client: &str, i: usize) -> String {
    format!("{client}{i} ")
}

#[tokio::test]
async fn two_editors_typing_at_once_converge() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let doc = format!("{ws}/page");

    let mut a = server.connect(&ann_token).await;
    let mut b = server.connect(&bob_token).await;
    a.subscribe(&doc);
    b.subscribe(&doc);
    a.until("ann is subscribed", |c| c.docs.contains_key(&doc))
        .await;

    const EDITS: usize = 60;
    let mut seed = 7u32;
    for i in 0..EDITS {
        for (client, name) in [(&mut a, "a"), (&mut b, "b")] {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let text = client.text(&doc);
            let boundaries: Vec<u32> = std::iter::once(0)
                .chain(text.match_indices(' ').map(|(at, _)| at as u32 + 1))
                .collect();
            let at = boundaries[(seed >> 8) as usize % boundaries.len()];
            client.insert(&doc, at, &word(name, i));
        }
        if i % 10 == 0 {
            a.settle(Duration::from_millis(1)).await;
            b.settle(Duration::from_millis(1)).await;
        }
    }

    let expected_len: usize = (0..EDITS)
        .map(|i| word("a", i).len() + word("b", i).len())
        .sum();
    a.until("ann sees every edit", |c| {
        c.text(&doc).len() == expected_len
    })
    .await;
    b.until("bob sees every edit", |c| {
        c.text(&doc).len() == expected_len
    })
    .await;
    a.until("ann's edits are saved", |c| c.saved >= EDITS).await;
    b.until("bob's edits are saved", |c| c.saved >= EDITS).await;
    assert_eq!(a.text(&doc), b.text(&doc));
    for i in 0..EDITS {
        assert!(a.text(&doc).contains(&word("a", i)));
        assert!(a.text(&doc).contains(&word("b", i)));
    }

    let key = DocKey::parse(&doc).unwrap();
    let stored = server.state.db.with(|c| docs::load(c, &key)).unwrap().0;
    assert_eq!(text_of(&stored), a.text(&doc));

    let (_, cat_token) = {
        let (cat, token) = server.user("cat");
        server
            .state
            .db
            .with(|c| folio_server::workspaces::add_member(c, &ws, &cat, Role::Viewer))
            .unwrap();
        (cat, token)
    };
    let mut c = server.connect(&cat_token).await;
    c.subscribe(&doc);
    c.until("a late joiner gets everything", |c| {
        c.text(&doc).len() == expected_len
    })
    .await;
    assert_eq!(c.text(&doc), a.text(&doc));
}

#[tokio::test]
async fn a_viewer_cannot_write() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (vic, vic_token) = server.user("vic");
    let ws = server.workspace(&ann, &[(&vic, Role::Viewer)]);
    let doc = format!("{ws}/page");

    let mut a = server.connect(&ann_token).await;
    a.subscribe(&doc);
    a.insert(&doc, 0, "Owner's text");
    a.until("saved", |c| c.saved == 1).await;

    let mut v = server.connect(&vic_token).await;
    v.subscribe(&doc);
    v.until("the viewer can read", |c| c.text(&doc) == "Owner's text")
        .await;
    v.settle(Duration::from_millis(100)).await;
    assert!(
        v.denied.is_empty(),
        "a viewer's empty sync reply is fine: {:?}",
        v.denied
    );

    v.insert(&doc, 0, "Vandalism! ");
    v.until("the write is refused", |c| !c.denied.is_empty())
        .await;
    assert_eq!(v.denied, [(doc.clone(), DENIED_READ_ONLY.to_owned())]);
    assert_eq!(v.saved, 0);

    a.settle(Duration::from_millis(200)).await;
    assert_eq!(a.text(&doc), "Owner's text");
    let mut fresh = server.connect(&ann_token).await;
    fresh.subscribe(&doc);
    fresh
        .until("synced", |c| c.text(&doc) == "Owner's text")
        .await;
    fresh.settle(Duration::from_millis(100)).await;
    assert_eq!(fresh.text(&doc), "Owner's text");
}

#[tokio::test]
async fn outsiders_and_bad_names_are_refused() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (_, eve_token) = server.user("eve");
    let ws = server.workspace(&ann, &[]);
    let doc = format!("{ws}/page");

    let mut a = server.connect(&ann_token).await;
    a.subscribe(&doc);
    a.insert(&doc, 0, "secret");
    a.until("saved", |c| c.saved == 1).await;

    let mut e = server.connect(&eve_token).await;
    e.subscribe(&doc);
    e.insert(&doc, 0, "hi");
    e.subscribe("../etc/passwd");
    e.until("three refusals", |c| c.denied.len() == 3).await;
    assert_eq!(
        e.denied,
        [
            (doc.clone(), DENIED_NOT_A_MEMBER.to_owned()),
            (doc.clone(), DENIED_NOT_A_MEMBER.to_owned()),
            ("../etc/passwd".to_owned(), DENIED_BAD_DOC.to_owned()),
        ]
    );
    assert_eq!(e.text(&doc), "hi");
    a.settle(Duration::from_millis(100)).await;
    assert_eq!(a.text(&doc), "secret");

    let unauthenticated =
        SyncClient::connect(&format!("ws://{}/api/v1/sync", server.addr), None).await;
    assert!(unauthenticated.is_err());
    let wrong =
        SyncClient::connect(&format!("ws://{}/api/v1/sync", server.addr), Some("nope")).await;
    assert!(wrong.is_err());
}

#[tokio::test]
async fn offline_edits_upload_on_reconnect() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let doc = format!("{ws}/page");

    let mut a = server.connect(&ann_token).await;
    a.subscribe(&doc);
    a.insert(&doc, 0, "shared");
    a.until("saved", |c| c.saved == 1).await;

    let mut b = server.connect(&bob_token).await;
    b.subscribe(&doc);
    b.until("bob has it", |c| c.text(&doc) == "shared").await;
    let offline = std::mem::take(&mut b.docs);
    b.close();

    a.insert(&doc, 6, " online");
    a.until("saved", |c| c.saved == 2).await;

    let mut b = server.connect(&bob_token).await;
    b.docs = offline;
    b.insert_offline(&doc, 0, "offline ");
    b.subscribe(&doc);
    b.until("bob catches up", |c| {
        c.text(&doc) == "offline shared online"
    })
    .await;
    b.until("bob's upload is saved", |c| c.saved == 1).await;
    a.until("ann gets bob's offline edit", |c| {
        c.text(&doc) == "offline shared online"
    })
    .await;
}

#[tokio::test]
async fn presence_is_relayed_and_cleared_on_disconnect() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Viewer)]);
    let doc = format!("{ws}/page");

    let mut a = server.connect(&ann_token).await;
    a.subscribe(&doc);
    a.set_presence(&doc, 11, 1, r#"{"user":{"name":"Ann"}}"#);

    let mut b = server.connect(&bob_token).await;
    b.subscribe(&doc);
    b.until("bob sees ann", |c| {
        c.presence.get(&doc).is_some_and(|p| p.contains_key(&11))
    })
    .await;
    b.set_presence(&doc, 22, 1, r#"{"user":{"name":"Bob"}}"#);
    a.until("ann sees bob", |c| {
        c.presence.get(&doc).is_some_and(|p| p.contains_key(&22))
    })
    .await;

    b.close();
    a.until("bob's cursor goes away", |c| {
        c.presence.get(&doc).is_some_and(|p| !p.contains_key(&22))
    })
    .await;

    let mut c = server.connect(&ann_token).await;
    c.subscribe(&doc);
    c.until("a newcomer sees ann", |c| {
        c.presence
            .get(&doc)
            .is_some_and(|p| p.len() == 1 && p.contains_key(&11))
    })
    .await;

    a.send(Frame::new(&doc, Message::Custom(MSG_UNSUBSCRIBE, vec![])));
    c.until("ann left the page", |c| {
        c.presence.get(&doc).is_some_and(|p| p.is_empty())
    })
    .await;
}

#[tokio::test]
async fn many_docs_share_one_socket() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let other = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let names: Vec<String> = (0..20)
        .map(|i| format!("{}/page-{i}", if i % 2 == 0 { &ws } else { &other }))
        .collect();

    let mut a = server.connect(&ann_token).await;
    let mut b = server.connect(&bob_token).await;
    for name in &names {
        a.subscribe(name);
        b.subscribe(name);
    }
    a.until("subscribed", |c| c.docs.len() == names.len()).await;
    for (i, name) in names.iter().enumerate() {
        a.insert(name, 0, &format!("doc {i}"));
    }
    b.until("bob gets every doc", |c| {
        names
            .iter()
            .enumerate()
            .all(|(i, n)| c.text(n) == format!("doc {i}"))
    })
    .await;
    assert_eq!(server.state.hub.connections(), 2);
    assert_eq!(server.state.hub.open_docs(), names.len());
}

#[tokio::test]
async fn a_slow_reader_still_gets_every_doc_it_asked_for() {
    const ASKED: usize = 1500;
    let server = TestServer::start().await;
    let (ann, token) = server.user("ann");
    let ws = server.workspace(&ann, &[]);
    let doc = format!("{ws}/page");
    let mut writer = server.connect(&token).await;
    writer.subscribe(&doc);
    writer.insert(&doc, 0, &"long text ".repeat(4_000));
    writer.until("saved", |c| c.saved == 1).await;

    let mut request = server.sync_url().into_client_request().unwrap();
    request
        .headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    let (socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let (mut sink, mut stream) = socket.split();
    let ask = Frame::new(
        &*doc,
        Message::Sync(SyncMessage::SyncStep1(Default::default())),
    )
    .encode();
    let asking = tokio::spawn(async move {
        for _ in 0..ASKED {
            sink.send(WsMessage::Binary(ask.clone().into()))
                .await
                .unwrap();
        }
        sink
    });
    tokio::time::sleep(Duration::from_secs(2)).await;

    let mut answers = 0;
    while answers < ASKED {
        let next = tokio::time::timeout(Duration::from_secs(10), stream.next()).await;
        let Ok(Some(Ok(message))) = next else {
            panic!("the server hung up after {answers} answers");
        };
        if let WsMessage::Binary(bytes) = message
            && let Message::Sync(SyncMessage::SyncStep2(_)) = Frame::decode(&bytes).unwrap().message
        {
            answers += 1;
        }
    }
    drop(asking.await.unwrap());
}

#[tokio::test]
async fn removing_a_member_cuts_them_off() {
    let server = TestServer::start().await;
    let (ann, ann_token) = server.user("ann");
    let (bob, bob_token) = server.user("bob");
    let ws = server.workspace(&ann, &[(&bob, Role::Editor)]);
    let doc = format!("{ws}/page");

    let mut a = server.connect(&ann_token).await;
    let mut b = server.connect(&bob_token).await;
    a.subscribe(&doc);
    b.subscribe(&doc);
    b.insert(&doc, 0, "before");
    a.until("ann sees bob", |c| c.text(&doc) == "before").await;

    let (status, _) = server
        .api(
            Method::DELETE,
            &format!("/workspaces/{ws}/members/{bob}"),
            Some(&ann_token),
            None,
        )
        .await;
    assert_eq!(status, 204);
    b.until("bob is told", |c| !c.denied.is_empty()).await;
    assert_eq!(b.denied[0].1, DENIED_NOT_A_MEMBER);

    a.insert(&doc, 6, " after");
    b.insert(&doc, 0, "sneaky ");
    a.until("saved", |c| c.saved == 1).await;
    b.settle(Duration::from_millis(200)).await;
    assert_eq!(b.text(&doc), "sneaky before", "no more updates reach bob");
    a.settle(Duration::from_millis(100)).await;
    assert_eq!(a.text(&doc), "before after");
}

#[tokio::test]
async fn logging_out_closes_the_socket() {
    let server = TestServer::start().await;
    let (ann, token) = server.user("ann");
    let ws = server.workspace(&ann, &[]);
    let mut a = server.connect(&token).await;
    a.subscribe(&format!("{ws}/page"));
    a.until("subscribed", |c| !c.docs.is_empty()).await;
    let (status, _) = server
        .api(Method::POST, "/logout", Some(&token), None)
        .await;
    assert_eq!(status, 204);
    a.until("closed", |c| c.closed).await;
}

#[tokio::test]
async fn docs_survive_a_restart_and_compact() {
    let server = TestServer::start().await;
    let (ann, token) = server.user("ann");
    let ws = server.workspace(&ann, &[]);
    let doc = format!("{ws}/page");
    let mut a = server.connect(&token).await;
    a.subscribe(&doc);
    let edits = docs::COMPACT_THRESHOLD + 5;
    for i in 0..edits {
        let at = a.text(&doc).len() as u32;
        a.insert(&doc, at, &format!("{} ", i % 10));
    }
    a.until("everything saved", |c| c.saved == edits).await;
    let expected = a.text(&doc);
    let key = DocKey::parse(&doc).unwrap();
    let pending = server.state.db.with(|c| docs::pending(c, &key)).unwrap();
    assert!(
        pending < docs::COMPACT_THRESHOLD,
        "the log was compacted ({pending} left)"
    );
    a.close();

    let dir = server.stop().await;
    let server = TestServer::start_in(dir, Config::default()).await;
    let mut b = server.connect(&token).await;
    b.subscribe(&doc);
    b.until("the doc is back", |c| c.text(&doc) == expected)
        .await;
    let (status, body) = server.api(Method::GET, "/me", Some(&token), None).await;
    assert_eq!(status, 200);
    assert_eq!(body["workspaces"][0]["id"], json!(ws));
}
