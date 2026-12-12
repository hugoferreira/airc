//! The daemon integration suite installs the contact after both real
//! decisions. Seed only the final sealed row here to test the processes.
use super::*;
use airc_api::text as tokens;
use airc_crypto::{OsEntropy, Registry};
use airc_daemon::state::{Journal, Keys, Paths};
use airc_net::iroh::endpoint_of;
use airc_node::Node;
use airc_proto::{TransportBinding, TransportKind, introduction::Contact};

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
