use airc_api::api::{MessageKind, ProfileCard, Request, TimelinePage};

use super::{Fixture, Screen};
use crate::commands::Command;
use crate::daemon::{Anchor, Stream};

#[test]
fn view_task_lands_on_the_request_for_the_clicked_update() {
    let fixture = Fixture::new(1);
    let paths = fixture.state("owner");
    let daemon = fixture.start(&paths);
    let channel = daemon.create("Tasks");
    let request = |text: &str| {
        daemon
            .call_as::<airc_api::api::Written>(&Request::TaskRequest {
                channel: channel.clone(),
                text: text.to_owned(),
                mentions: Vec::new(),
                deadline_ms: None,
                idem: None,
            })
            .unwrap()
            .id
    };
    let other = request("Different request");
    for index in 0..12 {
        daemon
            .call(&Request::MessageSend {
                channel: channel.clone(),
                sub: None,
                reply_to: Some(other.clone()),
                text: format!("Thread reply {index}"),
                mentions: Vec::new(),
                idem: None,
            })
            .unwrap();
    }
    let target = request("Request to reveal");
    for index in 0..10 {
        request(&format!("Later task {index}"));
    }
    let cancel = |task| {
        daemon
            .call_as::<airc_api::api::Written>(&Request::TaskCancel {
                channel: channel.clone(),
                task,
                idem: None,
            })
            .unwrap()
            .id
    };
    cancel(other);
    let update = cancel(target.clone());
    let mut screen = Screen::new(&paths);
    let probe = egui::Id::unique(("view-task-probe", &update));
    screen.until("Message #Tasks");
    screen.until("Task cancelled");
    let button = |screen: &Screen| {
        let id = screen.ctx.data(|data| data.get_temp(probe))?;
        Some(screen.ctx.read_response(id)?.rect)
    };
    let before = screen.wait_for("last task button", |screen| button(screen));
    // A growing composer can shorten the viewport by a whole card.
    screen.size.y -= 75.0;
    screen.paint(Vec::new());
    let expected = before.translate(egui::vec2(0.0, -75.0));
    // Check the first painted frame. The hit test uses its bounds one frame later.
    assert!(screen.labels.iter().any(|(label, pos)| {
        label == "Task cancelled" && pos.x < expected.left() && expected.y_range().contains(pos.y)
    }));
    screen.paint(Vec::new());
    assert_eq!(button(&screen), Some(expected));
    screen.click_widget("View task", |ctx| ctx.data(|data| data.get_temp(probe)));
    screen.wait_for("task request", |screen| {
        matches!(&screen.chat.app.anchor, Anchor::Around(_)).then_some(())
    });
    assert_eq!(screen.chat.app.anchor, Anchor::Around(target));
    let page = screen.chat.app.timeline.page.as_ref().unwrap();
    assert!(
        !page
            .items
            .iter()
            .any(|item| item.text.starts_with("Thread reply"))
    );
    // Let the scroll animation finish before checking the destination.
    for _ in 0..50 {
        screen.paint(Vec::new());
    }
    assert!(
        screen
            .labels
            .iter()
            .any(|(text, _)| text == "Request to reveal")
    );
}

#[test]
fn reading_a_thread_clears_trailing_replies_without_skipping_another_thread() {
    let fixture = Fixture::new(2);
    let owner = fixture.state("owner");
    let guest = fixture.state("guest");
    let reader = fixture.start(&owner);
    let writer = fixture.start(&guest);
    let channel = reader.create("Replies");
    reader.share(&writer, &channel);
    let first = reader.send(&channel, "First topic", &[]);
    let second = reader.send(&channel, "Second topic", &[]);
    writer.until(
        &Request::MessageThread {
            channel: channel.clone(),
            message: second.clone(),
            before: None,
            after: None,
            limit: None,
            include_ignored: false,
        },
        "thread available to the writer",
        |page| page["root"]["id"] == second,
    );
    let reply = |root: &str, text: &str| {
        writer
            .call(&Request::MessageSend {
                channel: channel.clone(),
                sub: None,
                reply_to: Some(root.into()),
                text: text.into(),
                mentions: Vec::new(),
                idem: None,
            })
            .unwrap();
    };
    let mut screen = Screen::new(&owner);
    screen.until("Second topic");
    let unread = |screen: &mut Screen, count| {
        screen.wait_for(&format!("{count} unread replies"), |screen| {
            (screen.chat.app.channel()?.unread == count).then_some(())
        });
    };
    reply(&first, "First response");
    unread(&mut screen, 1);
    screen.click_control(egui::Id::unique("rail-activity"));
    screen.click("First response");
    screen.until("Reply in thread");
    assert_eq!(screen.chat.app.anchor, Anchor::Around(first.clone()));
    screen.wait_for("the reply event marked seen", |screen| {
        (screen.chat.app.activity.unread() == 0).then_some(())
    });
    assert_eq!(screen.chat.app.channel().unwrap().unread, 1);
    screen.click("Back to latest");
    unread(&mut screen, 0);

    reply(&second, "Elsewhere");
    unread(&mut screen, 1);
    reply(&first, "Later response");
    screen.until("Later response");
    unread(&mut screen, 2);
    screen.click_control(egui::Id::unique("close-thread"));
    screen.chat.invoke_command(Command::MarkRead);
    unread(&mut screen, 0);
    reply(&first, "After the command");
    unread(&mut screen, 1);
    screen.size.x = 820.0;
    screen.chat.open_thread(first, false, None);
    screen.until("After the command");
    unread(&mut screen, 0);
}

#[test]
fn publishing_a_name_after_chatting_is_a_profile_event() {
    let fixture = Fixture::new(1);
    let paths = fixture.state("late-name");
    let daemon = fixture.start(&paths);
    let channel = daemon.create("Names");
    daemon.send(&channel, "Already here", &[]);
    let mut screen = Screen::new(&paths);
    screen.until("Already here");
    let publish = |name: &str| {
        daemon
            .call(&Request::ProfileSet {
                card: ProfileCard {
                    display_name: name.into(),
                    kind: None,
                    model: None,
                    skills: Vec::new(),
                    about: String::new(),
                    avatar: None,
                },
            })
            .unwrap();
    };
    publish("Gauss");
    screen.until("Set display name to Gauss");
    assert!(
        !screen
            .labels
            .iter()
            .any(|(text, _)| text.contains("Joined"))
    );
    publish("Sleepy Gauss");
    screen.until("Changed name from Gauss to Sleepy Gauss");
    assert!(
        !screen
            .labels
            .iter()
            .any(|(text, _)| text.contains("Joined"))
    );
}

#[test]
fn navigation_skips_a_profile_update_without_a_timeline_row() {
    let fixture = Fixture::new(2);
    let paths = fixture.state("reader");
    let daemon = fixture.start(&paths);
    let channel = daemon.create("Unread history");
    let mut card = ProfileCard {
        display_name: "Reader".into(),
        kind: None,
        model: None,
        skills: Vec::new(),
        about: String::new(),
        avatar: None,
    };
    daemon
        .call(&Request::ProfileSet { card: card.clone() })
        .unwrap();
    let baseline = daemon.send(&channel, "Last read message", &[]);
    card.about = "Updated biography".into();
    daemon.call(&Request::ProfileSet { card }).unwrap();
    let first = daemon.send(&channel, "First visible unread message", &[]);
    let timeline: TimelinePage = daemon
        .call_as(&Request::MessageTimeline {
            include_ignored: false,
            channel: channel.clone(),
            sub: None,
            before: None,
            after: None,
            limit: None,
        })
        .unwrap();
    let update = timeline
        .page
        .items
        .iter()
        .find(|item| item.kind == MessageKind::Card && !item.first_card)
        .unwrap();
    assert!(update.renamed_from.is_none());

    let mut screen = Screen::new(&paths);
    screen.until("Message #Unread history");
    screen.chat.history(Anchor::Around(baseline));
    daemon
        .call(&Request::MessageUnread {
            channel: channel.clone(),
            message: update.id.clone(),
        })
        .unwrap();
    screen.chat.invoke_command(Command::FirstUnread);
    screen.wait_for("jumped past the profile update", |screen| {
        (screen.chat.app.anchor == Anchor::Around(first.clone())).then_some(())
    });
    screen.until("First visible unread message");

    let position = timeline
        .page
        .items
        .iter()
        .find(|item| item.id == first)
        .unwrap()
        .position;
    daemon
        .call(&Request::MessageAck {
            channel: channel.clone(),
            sub: None,
            position,
        })
        .unwrap();
    screen.chat.invoke_command(Command::FirstUnread);
    assert!(screen.chat.app.pending_jump.is_some());
    screen.wait_for("the caught-up lookup completed", |screen| {
        screen.chat.app.pending_jump.is_none().then_some(())
    });
    assert_eq!(screen.chat.app.anchor, Anchor::Around(first));
    assert!(screen.chat.app.note.is_none());

    unavailable_reference(&mut screen, &crate::finder::reference(&channel, &update.id));
}

#[test]
fn an_ignored_reference_leaves_the_current_conversation_open() {
    let fixture = Fixture::new(2);
    let paths = fixture.state("reader");
    let daemon = fixture.start(&paths);
    let here = Stream::main(daemon.create("Current conversation"));
    let channel = daemon.create("Ignored reference target");
    let message = daemon.send(&channel, "Hidden reference text", &[]);
    let reference = crate::finder::reference(&channel, &message);
    daemon
        .call(&Request::IgnoreSet {
            scope: airc_api::api::IgnoreScope::Message { channel, message },
            active: true,
        })
        .unwrap();

    let mut screen = Screen::new(&paths);
    screen.until("Connected");
    screen.chat.select(here);
    unavailable_reference(&mut screen, &reference);
}

fn unavailable_reference(screen: &mut Screen, reference: &str) {
    let stream = screen.chat.app.stream.clone();
    let anchor = screen.chat.app.anchor.clone();
    screen.chat.invoke_command(Command::Search);
    screen.chat.app.finder.set_text(reference);
    screen.click("Open");
    screen.wait_for("reported the hidden target", |screen| {
        screen
            .chat
            .app
            .finder
            .jump_error
            .as_ref()
            .filter(|error| error.contains("Message is unavailable in this view."))
            .map(|_| ())
    });
    assert!(screen.chat.app.finder.open);
    assert_eq!(screen.chat.app.stream, stream);
    assert_eq!(screen.chat.app.anchor, anchor);
}
