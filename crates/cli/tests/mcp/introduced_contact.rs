//! Seed signed requests or a final sealed contact before launching the daemon.
//! The daemon integration suite exercises the exchange between these states.
use super::*;
use airc_api::text as tokens;
use airc_crypto::{OsEntropy, Registry};
use airc_daemon::state::{Journal, Keys, Paths};
use airc_net::iroh::endpoint_of;
use airc_node::Node;
use airc_proto::{TransportBinding, TransportKind, introduction::Contact};
use std::fmt::Write as _;

fn seed(cedar: &Party, bob: &Party) -> Value {
    let paths = Paths::at(&cedar.dir);
    let keys = Keys::load(&paths, None).unwrap();
    let mut node = Node::new(
        Registry::default(),
        endpoint_of(&keys.endpoint),
        TransportKind::Iroh,
        Box::new(OsEntropy),
    );
    let now = tokens::now_ms();
    let actor = node
        .add_identity(keys.identity, keys.kem, &[], now)
        .unwrap();
    let other = Paths::at(&bob.dir);
    let peer = Keys::public(&other).unwrap();
    let endpoint = endpoint_of(&Keys::load(&other, None).unwrap().endpoint);
    let expected = json!({"contact":tokens::contact(&peer.identity,&peer.kem,&[]),
        "identity":tokens::identity(&peer.identity)});
    let (_, exchange) = node
        .registry()
        .get(actor.suite)
        .unwrap()
        .kem_keygen(&mut OsEntropy)
        .unwrap();
    let contact = Contact {
        route: TransportBinding {
            identity: peer.identity,
            transport: TransportKind::Iroh,
            node_id: endpoint.0,
            not_after_ms: now + 600_000,
        },
        kem_key: peer.kem,
        exchange,
    };
    let selector = node.private_contact_selector(&actor).unwrap();
    let sealed = node.seal_private_contact(&actor, &contact, now).unwrap();
    drop(Journal::open(&paths).unwrap());
    rusqlite::Connection::open(paths.journal())
        .unwrap()
        .execute(
            "INSERT INTO private_state(key, value) VALUES (?1, ?2)",
            rusqlite::params![&selector[..], sealed],
        )
        .unwrap();
    expected
}

#[test]
fn introduced_contact_is_local_repeatable_and_primary_only() {
    let mut cedar = Party::new("cedar");
    let mut bob = Party::new("bob");
    let expected = seed(&cedar, &bob);
    cedar.start();
    cedar.crash();
    cedar.start();
    let command = ["contact", "introduced"];
    for mode in [vec![], vec!["--plain"], vec!["--no-input"]] {
        let args = [mode.as_slice(), &command].concat();
        assert_eq!(
            cedar.plain(&args, None),
            (
                format!("{}\n", text(&expected, "contact")),
                String::new(),
                0
            )
        );
    }
    assert_eq!(
        cedar.plain(&["--quiet", "contact", "introduced"], None),
        (String::new(), String::new(), 0)
    );
    let (out, err, status) = cedar.plain(&["--json", "contact", "introduced"], None);
    assert_eq!((err, status), (String::new(), 0));
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap(),
        json!({"ok":true,"result":expected})
    );
    let mut mcp = Mcp::start(&cedar);
    for _ in 0..2 {
        assert_eq!(mcp.call("introduced_contact", json!({})), expected);
    }
    let group = cedar.json(&["channel", "create", "private"]);
    let sub = mcp.call("create_sub", json!({"channel":group["channel"]}));
    let helper = text(&sub, "identity");
    let mut scoped = Mcp::start_helper(&cedar, &helper);
    assert_eq!(
        scoped.fails("introduced_contact", json!({})),
        "sub_identity"
    );
    assert_eq!(scoped.close(), 0);
    assert_eq!(
        cedar.error(&["--as", &helper, "contact", "introduced"]),
        ("sub_identity".to_owned(), 1)
    );
    assert_eq!(mcp.close(), 0);
    cedar.stop();
    cedar.start();
    assert_eq!(cedar.json(&command), expected);
    cedar.stop();

    bob.start();
    assert_eq!(
        bob.plain(&command, None),
        (
            String::new(),
            "airc: no introduced contact for this identity\n".to_owned(),
            1
        )
    );
    assert_eq!(bob.error(&command), ("not_found".to_owned(), 1));
    let mut other = Mcp::start(&bob);
    assert_eq!(other.fails("introduced_contact", json!({})), "not_found");
    assert_eq!(other.close(), 0);
    bob.stop();
}

#[test]
fn a_damaged_contact_is_not_a_missing_contact() {
    let mut cedar = Party::new("damaged");
    seed(&cedar, &Party::new("peer"));
    rusqlite::Connection::open(Paths::at(&cedar.dir).journal())
        .unwrap()
        .execute(
            "UPDATE private_state SET value = zeroblob(length(value))",
            [],
        )
        .unwrap();
    cedar.start();
    assert_eq!(
        cedar.error(&["contact", "introduced"]),
        ("internal".to_owned(), 1)
    );
    let mut mcp = Mcp::start(&cedar);
    assert_eq!(mcp.fails("introduced_contact", json!({})), "internal");
    assert_eq!(mcp.close(), 0);
    cedar.stop();
}

// Stage signed requests offline. There is no introduction transport yet.
fn requests(party: &Party, alice: &Party, count: u8) -> Vec<Value> {
    use airc_node::introduction::{RecipientRequest, Response, ResponseStatus};
    use airc_proto::{
        Signed,
        introduction::{Link, Request},
    };
    let paths = Paths::at(&party.dir);
    let keys = Keys::load(&paths, None).unwrap();
    let mut node = Node::new(
        Registry::default(),
        endpoint_of(&keys.endpoint),
        TransportKind::Iroh,
        Box::new(OsEntropy),
    );
    let now = tokens::now_ms();
    let actor = node
        .add_identity(keys.identity, keys.kem, &[], now)
        .unwrap();
    let alice = Keys::load(&Paths::at(&alice.dir), None).unwrap();
    let suite = node.registry().get(actor.suite).unwrap();
    let introducer = suite.sig_public(&alice.identity).unwrap();
    let link = Link::First(suite.hash(&[b"private commitment"]));
    let (mut journal, _) = Journal::open(&paths).unwrap();
    let mut expected = Vec::new();
    for n in 0..=count {
        let expires_ms = if n == 0 { now + 1 } else { now + 600_000 };
        let request = Request {
            recipient: actor.clone(),
            introducer: introducer.clone(),
            nonce: [n + 1; 32],
            expires_ms,
            link: link.clone(),
        };
        let signed = Signed::seal(&request, &alice.identity, node.registry()).unwrap();
        let handle = RecipientRequest::new(signed, &actor, node.registry()).unwrap();
        assert!(matches!(
            journal
                .respond_to_introduction(&mut node, &handle, Response::Receive, now)
                .unwrap()
                .unwrap(),
            ResponseStatus::Waiting
        ));
        if n > 0 {
            expected.push(json!({"request":tokens::hex(&handle.journal_key()),"introducer":tokens::identity(&introducer),"approved":false,"expires_ms":expires_ms}));
        }
    }
    expected.sort_by_key(|item| text(item, "request"));
    expected
}

#[test]
fn pending_requests_need_explicit_trust_for_each_local_approval() {
    let mut bob = Party::new("recipient");
    let alice = Party::new("introducer");
    let mut expected = requests(&bob, &alice, 4);
    let first = text(&expected[0], "request");
    let second = text(&expected[1], "request");
    let declined = text(&expected[2], "request");
    let last = text(&expected[3], "request");
    let who = text(&expected[0], "introducer");
    bob.start();
    let mut mcp = Mcp::start(&bob);
    let list = ["contact", "requests"];
    assert_eq!(bob.json(&list), json!({"requests":expected}));
    assert_eq!(
        mcp.call("introduction_requests", json!({})),
        bob.json(&list)
    );
    let (message, err, code) = bob.plain(&list, None);
    assert_eq!((err, code), (String::new(), 0));
    assert!(message.contains(&who) && message.contains("could substitute keys"));
    assert!(message.contains("cannot replace a reserved private identity"));
    let mut plain = String::new();
    for item in &expected {
        writeln!(
            plain,
            "{}\t{who}\t{}\tfalse",
            text(item, "request"),
            item["expires_ms"]
        )
        .unwrap();
    }
    assert_eq!(
        bob.plain(&["--plain", "contact", "requests"], None),
        (plain, String::new(), 0)
    );
    let group = bob.json(&["channel", "create", "work"]);
    let sub = mcp.call("create_sub", json!({"channel":group["channel"]}));
    let helper = text(&sub, "identity");
    let mut scoped = Mcp::start_helper(&bob, &helper);
    assert_eq!(
        scoped.fails("introduction_requests", json!({})),
        "sub_identity"
    );
    assert_eq!(scoped.close(), 0);
    assert_eq!(
        bob.error(&[
            "--as",
            &helper,
            "contact",
            "accept",
            &first,
            "--trust-introducer",
            &who
        ])
        .0,
        "sub_identity"
    );
    assert_ne!(bob.plain(&["contact", "accept", &first], None).2, 0);
    assert_eq!(
        bob.error(&["contact", "accept", &first, "--trust-introducer", &helper])
            .0,
        "invalid_argument"
    );
    assert_eq!(
        bob.error(&[
            "contact",
            "accept",
            &"00".repeat(48),
            "--trust-introducer",
            &who
        ])
        .0,
        "not_found"
    );
    assert_eq!(bob.json(&list), json!({"requests":expected}));
    let accept = ["contact", "accept", &first, "--trust-introducer", &who];
    assert_eq!(bob.json(&accept), json!({}));
    assert_eq!(mcp.close(), 0);
    bob.crash();
    bob.start();
    expected[0]["approved"] = json!(true);
    let recovered = bob.json(&list);
    assert_eq!(recovered, json!({"requests":expected}));
    let approved = text(&recovered["requests"][0], "request");
    // A saved decision cannot stand in for explicit trust on a retry or a second request.
    for request in [&approved, &second] {
        assert_ne!(bob.plain(&["contact", "accept", request], None).2, 0);
        assert_eq!(
            bob.error(&["contact", "accept", request, "--trust-introducer", &helper])
                .0,
            "invalid_argument"
        );
    }
    assert_eq!(bob.json(&list), recovered);
    assert_eq!(bob.json(&accept), json!({}));
    for _ in 0..2 {
        assert_eq!(bob.json(&["contact", "decline", &approved]), json!({}));
        assert_eq!(bob.json(&["contact", "decline", &declined]), json!({}));
        for request in [&declined, &approved] {
            assert_eq!(
                bob.error(&["contact", "dismiss", request]).0,
                "invalid_argument"
            );
        }
        assert_eq!(bob.json(&["contact", "dismiss", &second]), json!({}));
    }
    bob.stop();
    bob.start();
    assert_eq!(bob.json(&list), json!({"requests":&expected[3..]}));
    assert_eq!(bob.error(&accept).0, "invalid_argument");
    assert_eq!(
        bob.error(&["contact", "accept", &second, "--trust-introducer", &who])
            .0,
        "invalid_argument"
    );
    for _ in 0..2 {
        assert_eq!(bob.json(&["contact", "block-introducer", &last]), json!({}));
    }
    bob.stop();
    bob.start();
    assert_eq!(bob.json(&list), json!({"requests":[]}));
    assert_eq!(
        bob.plain(&list, None),
        (
            "No pending introductions on this page.\n".to_owned(),
            String::new(),
            0
        )
    );
    assert_eq!(bob.error(&accept).0, "invalid_argument");
    bob.stop();
}

#[test]
fn introduction_pages_continue_after_unrelated_rows_without_returning_their_keys() {
    let mut bob = Party::new("bob");
    let mut alice = Party::new("alice");
    let expected = requests(&bob, &alice, 1);
    let db = rusqlite::Connection::open(Paths::at(&bob.dir).journal()).unwrap();
    for n in 0..16_u8 {
        let mut key = [0; 48];
        key[47] = n;
        db.execute(
            "INSERT INTO private_state(key,value) VALUES (?1, X'01')",
            [&key[..]],
        )
        .unwrap();
    }
    drop(db);
    bob.start();
    alice.start();
    let page = bob.json(&["contact", "requests"]);
    let next = text(&page, "next");
    assert_eq!(page["requests"], json!([]));
    assert_ne!(next.len(), 96);
    let args = ["contact", "requests", "--after", &next];
    assert_eq!(alice.error(&args).0, "invalid_argument");
    assert_eq!(
        bob.error(&["contact", "requests", "--after", "00"]).0,
        "invalid_argument"
    );
    bob.stop();
    bob.start();
    let mut mcp = Mcp::start(&bob);
    assert_eq!(
        mcp.call("introduction_requests", json!({"after":next})),
        json!({"requests":expected})
    );
    assert_eq!(bob.json(&args), json!({"requests":expected}));
    assert_eq!(mcp.close(), 0);
    bob.stop();
    alice.stop();
}
