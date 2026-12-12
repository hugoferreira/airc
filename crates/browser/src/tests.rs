use super::*;

fn page(cursor: &str) -> Event {
    Event::Page(Page {
        cursor: cursor.into(),
        messages: Vec::new(),
        more: false,
    })
}

#[test]
fn refused_navigation_cannot_unlock_a_send_or_clear_a_later_draft() {
    let mut view = View {
        draft: "first".into(),
        ..View::default()
    };
    view.read(Some("anchor".into()));
    assert!(view.post([1; 16]).is_none());
    assert!(matches!(
        view.update(Event::Refused),
        Some(Operation::Read { before: None, .. })
    ));
    assert!(view.busy());
    view.update(page("latest"));
    assert_eq!(view.draft, "first");
    assert!(view.post([2; 16]).is_some());
    // A response from the superseded follow can precede Sent.
    assert!(view.update(Event::Refused).is_some());
    assert!(view.busy());
    assert!(view.update(Event::Sent).is_none());
    assert!(view.draft.is_empty());
    view.update(page("after send"));
    assert!(!view.busy());
    view.draft.push_str("next");
    assert!(view.update(Event::Sent).is_none());
    assert_eq!(view.draft, "next");
}

#[test]
fn refused_reply_preserves_the_draft_and_follows_the_latest_page() {
    let mut view = View {
        draft: "keep this".into(),
        reply: Some("gone".into()),
        ..View::default()
    };
    assert!(matches!(view.post([1; 16]), Some(Operation::Send { .. })));
    assert!(view.update(page("retraction")).is_none());
    assert!(view.busy());
    assert!(matches!(
        view.update(Event::Refused),
        Some(Operation::Read {
            before: None,
            sub: None
        })
    ));
    assert!(
        matches!(view.update(page("latest")), Some(Operation::Follow { cursor, before: None, sub: None }) if cursor == "latest")
    );
    assert!(!view.busy());
    assert!(view.refused);
    assert_eq!(view.draft, "keep this");
    assert_eq!(view.reply.as_deref(), Some("gone"));
    view.update(page("new chat"));
    assert_eq!(view.page.unwrap().cursor, "new chat");
}

#[test]
fn lost_follow_anchor_falls_back_once() {
    let mut view = View::default();
    view.read(Some("anchor".into()));
    assert!(matches!(
        view.update(page("older")),
        Some(Operation::Follow {
            before: Some(_),
            ..
        })
    ));
    assert!(matches!(
        view.update(Event::Refused),
        Some(Operation::Read { before: None, .. })
    ));
    assert!(view.update(Event::Refused).is_none());
    assert!(!view.busy());
}
