//! The browser boundary against a running issuer and a separate native peer.
use crate::common::{Party, invite_writer, text};
use airc_web::{Event, Offer, Operation as Op, Page, Request, Response, Status, Token};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;
use tungstenite::{Message, WebSocket, client::IntoClientRequest};

const ORIGIN: &str = "https://chat.example";
struct Browser(WebSocket<TcpStream>);

fn start(issuer: &mut Party) -> u16 {
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    issuer.start_with(&["--web-port", &port.to_string(), "--web-origin", ORIGIN]);
    port
}

impl Browser {
    fn connect(port: u16, origin: &str) -> Option<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = format!("ws://127.0.0.1:{port}/airc/v1")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("origin", origin.parse().unwrap());
        tungstenite::client(request, stream)
            .ok()
            .map(|(ws, _)| Self(ws))
    }
    fn open(port: u16) -> (Self, Vec<Offer>) {
        let mut b = Self::connect(port, ORIGIN).unwrap();
        let Event::Offers(offers) = b.next() else {
            panic!()
        };
        (b, offers)
    }
    fn send(&mut self, op: Op) {
        self.0
            .send(Message::text(
                serde_json::to_string(&Request::V1(op)).unwrap(),
            ))
            .unwrap();
    }
    fn next(&mut self) -> Event {
        let bytes = self.0.read().unwrap().into_data();
        let Response::V1(event) = serde_json::from_slice(&bytes).unwrap();
        event
    }
    fn closed(&mut self) {
        match self.0.read() {
            Err(tungstenite::Error::Io(e)) => assert!(!matches!(
                e.kind(),
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
            )),
            Err(_) | Ok(Message::Close(_)) => {}
            _ => panic!("received data after invalidation"),
        }
    }
    fn authenticate(&mut self, token: Option<Token>, op: Op) -> (Token, Status) {
        self.send(op);
        let Event::Challenge(c) = self.next() else {
            panic!()
        };
        let token = token.unwrap_or_else(|| Token::generate(c.id).unwrap());
        self.send(Op::Proof {
            key: c.guest.as_ref().map(|_| token.public().unwrap()),
            signature: token.prove(ORIGIN, &c).unwrap(),
        });
        let Event::Status(status) = self.next() else {
            panic!()
        };
        (token, status)
    }
    fn page(&mut self) -> Page {
        self.send(Op::Read {
            before: None,
            sub: None,
        });
        let Event::Page(page) = self.next() else {
            panic!()
        };
        page
    }
}

#[test]
fn browser_writer_and_guest_use_distinct_epochs_and_fixed_deadlines() {
    let mut issuer = Party::new("web-issuer");
    let port = start(&mut issuer);
    assert!(Browser::connect(port, "https://other.example").is_none());
    let group = text(&issuer.json(&["channel", "create", "browser"]), "channel");
    let mut peer = Party::new("web-peer");
    peer.start();
    invite_writer(&issuer, &peer, &group);
    let helper = text(&issuer.json(&["sub", "create", &group]), "identity");
    let old = text(
        &issuer.json(&["message", "send", &group, "earlier chat"]),
        "id",
    );
    let registration = issuer.json(&["web", "issue", &helper, "--origin", ORIGIN]);
    let (mut writer, offers) = Browser::open(port);
    assert!(offers.is_empty());
    let token = Token::parse(&text(&registration, "token")).unwrap();
    let login = Op::Login { id: token.id };
    let (_, session) = writer.authenticate(Some(token), login);
    assert!(session.writer);
    assert_eq!(session.identity, helper);
    assert_eq!(writer.page().messages[0].id, old);
    issuer.json(&[
        "web",
        "offer",
        &group,
        "--origin",
        ORIGIN,
        "--allow-anonymous",
    ]);
    let (mut guest, offers) = Browser::open(port);
    let (token, status) = guest.authenticate(None, Op::Guest { id: offers[0].id });
    assert!(status.guest && !status.writer);
    let page = guest.page();
    assert!(page.messages.is_empty());
    let send = || Op::Send {
        text: "after grant".into(),
        idem: [7; 16],
        reply: Some(old.clone()),
        sub: None,
    };
    guest.send(send());
    assert!(matches!(guest.next(), Event::Refused));
    guest.send(Op::Follow {
        cursor: page.cursor,
        before: None,
        sub: None,
    });
    writer.send(send());
    assert!(matches!(writer.next(), Event::Sent));
    let Event::Page(page) = guest.next() else {
        panic!()
    };
    assert_eq!(page.messages.len(), 1);
    assert!(page.messages[0].reply.is_none());
    assert_eq!(page.messages[0].author, helper);
    assert_eq!(writer.page().messages[1].reply.as_ref().unwrap().0, old);
    peer.until(&["message", "read", &group, "--after", "0"], |r| {
        r["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["author"] == helper && m["text"] == "after grant")
    });
    issuer.json(&["web", "revoke", &text(&registration, "id")]);
    writer.closed();
    issuer.stop();
    let port = start(&mut issuer);
    let (mut resumed, _) = Browser::open(port);
    let login = Op::Login { id: token.id };
    let (_, resumed_status) = resumed.authenticate(Some(token), login);
    assert_eq!(status.expires_ms, resumed_status.expires_ms);
    assert_eq!(resumed.page().messages.len(), 1);
    issuer.json(&["web", "withdraw", &group]);
    resumed.closed();
    issuer.until(&["sub", "list"], |r| {
        r["subs"].as_array().unwrap().len() == 1
    });
}

#[test]
fn browser_idle_tabs_expire_together_and_a_proof_does_not_cross_connections() {
    let mut issuer = Party::new("web-expiry");
    let port = start(&mut issuer);
    let group = text(&issuer.json(&["channel", "create", "expiry"]), "channel");
    issuer.json(&[
        "web",
        "offer",
        &group,
        "--ttl",
        "3",
        "--origin",
        ORIGIN,
        "--allow-anonymous",
    ]);
    let (mut first, offers) = Browser::open(port);
    let (token, status) = first.authenticate(None, Op::Guest { id: offers[0].id });
    let (mut second, _) = Browser::open(port);
    let (mut third, _) = Browser::open(port);
    for client in [&mut second, &mut third] {
        client.send(Op::Login { id: token.id });
    }
    let Event::Challenge(c) = second.next() else {
        panic!()
    };
    assert!(matches!(third.next(), Event::Challenge(_)));
    for client in [&mut third, &mut second] {
        client.send(Op::Proof {
            key: None,
            signature: token.prove(ORIGIN, &c).unwrap(),
        });
    }
    third.closed();
    let Event::Status(again) = second.next() else {
        panic!()
    };
    assert_eq!(again.expires_ms, status.expires_ms);
    first.closed();
    second.closed();
    assert!(airc_api::text::now_ms() >= status.expires_ms);
    issuer.until(&["sub", "list"], |r| r["subs"] == serde_json::json!([]));
}
