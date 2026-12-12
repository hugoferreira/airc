//! Detached signatures only. No fixture sends a control message.
use super::{Protocol, support::key};
use airc_crypto::{
    Registry, SeededEntropy, SuiteId,
    suites::{Classic, Hybrid, PostQuantum},
};
use airc_proto::{
    Error, Signed,
    introduction::{Binding, Choice, Decision, Leg, Link, Offer, Request, bindings},
};
use cucumber::{given, then, when};

#[derive(Debug)]
struct Pair {
    request: Signed<Request>,
    decision: Signed<Decision>,
}
impl Pair {
    fn leg(&self) -> Leg<'_> {
        Leg {
            request: &self.request,
            decision: &self.decision,
        }
    }
}
#[derive(Debug)]
pub(super) struct Case {
    suite: SuiteId,
    first: Pair,
    second: Pair,
    now: u64,
    result: Option<Result<[Binding; 2], Error>>,
}
const LINK_SALT: [u8; 32] = [0x75; 32];

fn contact(suite: SuiteId, recipient: &str, choice: Choice) -> ([u8; 32], Vec<u8>) {
    let (salt, identity) = match choice {
        Choice::Private => ([0xa7; 32], "Cedar"),
        Choice::Primary => ([0x61; 32], recipient),
    };
    let (_, encryption) = Registry::default()
        .get(suite)
        .unwrap()
        .kem_keygen(&mut SeededEntropy::new(
            format!("contact-{identity}").as_bytes(),
        ))
        .unwrap();
    (
        salt,
        airc_proto::encode(&(key(suite, identity).1, encryption)).unwrap(),
    )
}

fn pair(
    suite: SuiteId,
    recipient: &str,
    n: u8,
    previous: Option<airc_crypto::Digest>,
    choice: Choice,
) -> Pair {
    let registry = Registry::default();
    let (alice, introducer) = key(suite, "Alice");
    let (secret, public) = key(suite, recipient);
    let (request, opened) = Signed::seal_opened(
        Request {
            introducer: introducer.clone(),
            recipient: public.clone(),
            nonce: [n; 32],
            expires_ms: 100,
            link: match previous {
                None => Link::first(
                    &key(suite, "Bob").1,
                    &[2; 32],
                    &LINK_SALT,
                    &introducer,
                    &registry,
                )
                .unwrap(),
                Some(id) => Link::Second(id),
            },
        },
        &alice,
        &registry,
    )
    .unwrap();
    let (_, exchange) = registry
        .get(suite)
        .unwrap()
        .kem_keygen(&mut SeededEntropy::new(&[n]))
        .unwrap();
    let (salt, contact) = contact(suite, recipient, choice);
    let offer = Offer::new(exchange, &salt, &contact, &registry).unwrap();
    let decision = Signed::seal(
        &Decision {
            recipient: public,
            request: opened.id,
            acceptance: Some((choice, offer)),
            trusted_introducer: Some(introducer),
        },
        &secret,
        &registry,
    )
    .unwrap();
    Pair { request, decision }
}
fn case(w: &mut Protocol) -> &mut Case {
    w.introduction.as_deref_mut().unwrap()
}

#[given(
    regex = r"^Charlie and Bob explicitly trust Alice for one (classic|post-quantum|hybrid) introduction$"
)]
fn arrange(w: &mut Protocol, name: String) {
    let suite = match name.as_str() {
        "classic" => Classic::ID,
        "hybrid" => Hybrid::ID,
        "post-quantum" => PostQuantum::ID,
        _ => unreachable!(),
    };
    let first = pair(suite, "Charlie", 1, None, Choice::Private);
    let registry = Registry::default();
    let next = first
        .leg()
        .second_request(key(suite, "Bob").1, [2; 32], &LINK_SALT, 1, &registry)
        .unwrap();
    let id = first.decision.open(&registry).unwrap().id;
    let second = pair(suite, "Bob", 2, Some(id), Choice::Primary);
    assert_eq!(next, second.request.open(&registry).unwrap().value);
    w.introduction = Some(Box::new(Case {
        suite,
        first,
        second,
        now: 99,
        result: None,
    }));
}

#[given(
    regex = r"^(Charlie|Bob) (accepts without trust|declines|trusts another introducer|answers another request)$"
)]
fn change(w: &mut Protocol, who: String, what: String) {
    let c = case(w);
    let registry = Registry::default();
    let leg = if who == "Charlie" {
        &mut c.first
    } else {
        &mut c.second
    };
    let mut decision = leg.decision.open(&registry).unwrap().value;
    match what.as_str() {
        "accepts without trust" => decision.trusted_introducer = None,
        "declines" => {
            decision.acceptance = None;
            decision.trusted_introducer = None;
        }
        "trusts another introducer" => decision.trusted_introducer = Some(key(c.suite, "Dana").1),
        "answers another request" => {
            decision.request = pair(c.suite, &who, 3, None, Choice::Private)
                .request
                .open(&registry)
                .unwrap()
                .id
        }
        _ => unreachable!(),
    }
    leg.decision = Signed::seal(&decision, &key(c.suite, &who).0, &registry).unwrap();
}
#[given("Bob answers a different first approval")]
fn unrelated(w: &mut Protocol) {
    let c = case(w);
    let id = pair(c.suite, "Charlie", 4, None, Choice::Private)
        .decision
        .open(&Registry::default())
        .unwrap()
        .id;
    c.second = pair(c.suite, "Bob", 2, Some(id), Choice::Primary);
}
#[given(regex = r"^Alice changes the second (recipient|nonce)$")]
fn redirected(w: &mut Protocol, field: String) {
    let c = case(w);
    let id = c.first.decision.open(&Registry::default()).unwrap().id;
    let (who, nonce) = if field == "recipient" {
        ("Dana", 2)
    } else {
        ("Bob", 5)
    };
    assert!(
        c.first
            .leg()
            .second_request(
                key(c.suite, who).1,
                [nonce; 32],
                &LINK_SALT,
                1,
                &Registry::default()
            )
            .is_err()
    );
    // Also check an independently signed second request that bypassed the constructor.
    c.second = pair(c.suite, who, nonce, Some(id), Choice::Primary);
}

#[given("the introduction has reached its expiry")]
fn expired(w: &mut Protocol) {
    case(w).now = 100;
}

#[when("Alice verifies the two signed decisions")]
fn prepare(w: &mut Protocol) {
    let c = case(w);
    c.result = Some(bindings(
        c.first.leg(),
        c.second.leg(),
        &LINK_SALT,
        c.now,
        &Registry::default(),
    ));
}
#[then(regex = r#"^the introduction fails with "([^"]+)"$"#)]
fn failure(w: &mut Protocol, reason: String) {
    let error = case(w).result.as_ref().unwrap().as_ref().unwrap_err();
    let Error::Invalid(actual) = error else {
        panic!("unexpected error {error:?}")
    };
    assert_eq!(*actual, reason);
}
#[then("each recipient verifies only their own binding and the opposite contact")]
fn verify(w: &mut Protocol) {
    let c = case(w);
    let registry = Registry::default();
    let bindings = c.result.as_ref().unwrap().as_ref().unwrap();
    let signed = bindings
        .each_ref()
        .map(|b| Signed::seal(b, &key(c.suite, "Alice").0, &registry).unwrap());
    for (i, leg, peer, choice) in [
        (0, c.first.leg(), "Bob", Choice::Primary),
        (1, c.second.leg(), "Charlie", Choice::Private),
    ] {
        let (salt, contact) = contact(c.suite, peer, choice);
        let offer = leg.verify_binding(&signed[i], 99, &registry).unwrap();
        offer.check_contact(&salt, &contact, &registry).unwrap();
        assert!(offer.check_contact(&salt, b"different", &registry).is_err());
        assert!(offer.check_contact(&[9; 32], &contact, &registry).is_err());
        assert!(leg.verify_binding(&signed[1 - i], 99, &registry).is_err());
        assert!(leg.verify_binding(&signed[i], 100, &registry).is_err());
        let peer_key = key(c.suite, peer).1;
        assert!(
            !signed[i]
                .payload()
                .windows(peer_key.bytes.len())
                .any(|bytes| bytes == &peer_key.bytes[..])
        );
    }
}
#[then("a different introducer cannot replace the binding")]
fn substitution(w: &mut Protocol) {
    let c = case(w);
    let registry = Registry::default();
    let mut binding = c.result.as_ref().unwrap().as_ref().unwrap()[0].clone();
    let (secret, dana) = key(c.suite, "Dana");
    binding.introducer = dana;
    let forged = Signed::seal(&binding, &secret, &registry).unwrap();
    assert_eq!(
        c.first.leg().verify_binding(&forged, c.now, &registry),
        Err(Error::Invalid(
            "introduction binding does not match this leg"
        ))
    );
}
#[then("the first decision cannot start the second request")]
fn refused(w: &mut Protocol) {
    let c = case(w);
    assert!(
        c.first
            .leg()
            .second_request(
                key(c.suite, "Bob").1,
                [2; 32],
                &LINK_SALT,
                99,
                &Registry::default()
            )
            .is_err()
    );
}

#[then("Alice cannot open the intended second request with a different salt")]
fn wrong_salt(w: &mut Protocol) {
    let c = case(w);
    let registry = Registry::default();
    assert!(
        c.first
            .leg()
            .second_request(key(c.suite, "Bob").1, [2; 32], &[0x64; 32], 99, &registry)
            .is_err()
    );
    assert!(bindings(c.first.leg(), c.second.leg(), &[0x64; 32], 99, &registry).is_err());
}
