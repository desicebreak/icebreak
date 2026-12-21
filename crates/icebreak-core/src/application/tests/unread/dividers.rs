use super::*;
use icebreak_protocol::chat::{Direction, History};

#[test]
fn the_new_divider_waits_for_the_newest_page_when_kept_messages_show_first() {
    let general = "discord:10:21";
    let open = || {
        let mut app = connected();
        app.apply(unread_channel(true, 103));
        app.dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server("discord:10".into()),
        )));
        app.dispatch(Action::SelectRoom(general.into()));
        app.apply(window(general, Direction::Kept, true));
        app.apply(Event::Room(RoomEvent::Timeline {
            room: general.into(),
            messages: timeline(discord_messages(95..=106, &[])),
        }));
        app
    };
    let newest = |app: &mut Application, ids: std::ops::RangeInclusive<u64>| {
        app.apply(Event::Room(RoomEvent::Timeline {
            room: general.into(),
            messages: timeline(discord_messages(ids, &[])),
        }))
    };
    // What was kept holds unread messages, and shows at once, but newer ones
    // may be missing: no divider yet, and the view at its end reads nothing.
    let mut app = open();
    assert_eq!(app.state.first_unread, None);
    assert_eq!(app.state.unread_jump, 0);
    assert!(app.dispatch(Action::Reading(true)).is_empty());
    assert!(newest(&mut app, 95..=130).is_empty());
    assert_eq!(app.state.first_unread, None, "nor as a timeline comes");

    // The newest page came: the view goes to the divider, reading nothing.
    assert!(
        app.apply(window(general, Direction::Latest, true))
            .is_empty()
    );
    assert_eq!(app.state.first_unread.as_deref(), Some("d:104"));
    assert_eq!(app.state.unread_jump, 1);
    assert!(!app.state.reading && !app.state.caught_up);
    assert!(matches!(
        app.dispatch(Action::Reading(true)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == general
    ));

    // Without the newest page, it goes in from what's kept.
    let mut app = open();
    app.apply(Event::Room(RoomEvent::HistoryLoaded {
        room: general.into(),
        direction: Direction::Latest,
        history: History::Failed,
    }));
    assert_eq!(app.state.first_unread.as_deref(), Some("d:104"));

    // A newest page that no longer reaches the last read message asks for the
    // messages around it, once.
    let mut app = open();
    let effects = newest(&mut app, 200..=249);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Around { room, .. }))] if room == general
    ));
    assert!(
        app.apply(window(general, Direction::Latest, true))
            .is_empty()
    );
    assert_eq!(app.state.first_unread, None);
    app.apply(window(general, Direction::Around, false));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(90..=115, &[])),
    }));
    assert_eq!(app.state.first_unread.as_deref(), Some("d:104"));
}

#[test]
fn mark_as_read_on_the_unread_banner_reads_the_channel_and_takes_the_banner_away() {
    let general = "discord:10:21";
    let mut app = connected();
    app.apply(unread_channel(true, 103));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom(general.into()));
    app.apply(window(general, Direction::Around, true));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=110, &[104])),
    }));
    assert!(!app.state.caught_up, "the banner shows");
    assert!(matches!(
        app.dispatch(Action::MarkRead(general.into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == general
    ));
    assert!(app.state.caught_up, "the banner went");
    assert_eq!(
        app.state.first_unread.as_deref(),
        Some("d:105"),
        "the divider stays"
    );
}

#[test]
fn the_new_divider_marks_the_first_unread_message_until_the_channel_is_left() {
    let general = "discord:10:21";
    let mut app = connected();
    app.apply(unread_channel(true, 103));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom(general.into()));
    // The backend answers the messages around the last read one from
    // what it kept, which reaches it.
    app.apply(window(general, Direction::Around, true));
    assert_eq!(app.state.first_unread, None);
    // The view still at the end of what showed before reads nothing: the
    // divider isn't placed yet.
    assert!(app.dispatch(Action::Reading(true)).is_empty());
    let effects = app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=110, &[104])),
    }));
    assert!(
        effects.is_empty(),
        "the last read message is loaded, so no earlier history is, and \
         the view goes to the divider, not reading the channel yet"
    );
    // Alice's own message after the last read one isn't new to her.
    assert_eq!(app.state.first_unread.as_deref(), Some("d:105"));
    assert_eq!(app.state.unread_jump, 1, "shown once");
    assert!(!app.state.reading && !app.state.caught_up);
    assert!(
        !app.apply(unread_channel(true, 103))
            .iter()
            .any(|effect| matches!(
                effect,
                Effect::Backend(Command::Room(RoomCommand::MarkRead { .. }))
            )),
        "news of the channel doesn't read it either"
    );

    // Read down to the newest message, the channel is read, and the bar
    // back to the divider goes.
    app.dispatch(Action::Reading(false));
    assert!(matches!(
        app.dispatch(Action::Reading(true)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. }))] if room == general
    ));
    assert!(app.state.caught_up);

    // Reading the channel and newer messages leave the divider where it is.
    app.apply(unread_channel(false, 110));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=111, &[104])),
    }));
    assert_eq!(app.state.first_unread.as_deref(), Some("d:105"));
    assert_eq!(app.state.unread_jump, 1);
    assert!(app.dispatch(Action::JumpToUnread).is_empty());
    assert_eq!(app.state.unread_jump, 2);
    assert_eq!(app.state.jump, None, "the jump doesn't highlight");

    // Left and read, the channel has no divider when it opens again.
    app.dispatch(Action::SelectRoom("discord:10:22".into()));
    assert_eq!(app.state.first_unread, None);
    assert!(!app.state.caught_up);
    app.dispatch(Action::SelectRoom(general.into()));
    // The backend answers the messages around the last read one from
    // what it kept, which reaches it.
    app.apply(window(general, Direction::Around, true));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=111, &[104])),
    }));
    assert_eq!(app.state.first_unread, None);
    assert!(app.dispatch(Action::JumpToUnread).is_empty());
    assert_eq!(app.state.unread_jump, 2);
}

#[test]
fn mark_unread_reads_up_to_the_message_before_and_holds_until_the_channel_is_left() {
    let general = "discord:10:21";
    let mut app = connected();
    app.apply(unread_channel(false, 110));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom(general.into()));
    app.apply(window(general, Direction::Latest, true));
    let mut messages = discord_messages(95..=110, &[104]);
    // One later message mentions Alice.
    messages[14].mentions_me = true;
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(messages),
    }));
    app.dispatch(Action::Reading(true));
    assert!(app.marks_unread("d:107"));
    assert!(!app.marks_unread("d:999"), "not loaded");
    assert_eq!(
        app.state.message_link("d:107"),
        Some((
            "https://discord.com/channels/10/21/107".into(),
            "107".into()
        ))
    );
    // Reads stay in Icebreak here, so this does too.
    assert!(matches!(
        app.dispatch(Action::MarkUnread("d:107".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::MarkUnread {
            room,
            last: 106,
            mentions: 1,
            sync: false,
        }))] if room == general
    ));
    assert_eq!(app.state.first_unread.as_deref(), Some("d:107"));
    // Discord says it's unread, and the newest message in view doesn't
    // read it while it shows.
    let reads = |effects: &[Effect]| {
        effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::Backend(Command::Room(RoomCommand::MarkRead { .. }))
            )
        })
    };
    assert!(!reads(&app.apply(unread_channel(true, 106))));
    app.dispatch(Action::Reading(false));
    assert!(!reads(&app.dispatch(Action::Reading(true))));
    // Left, it reads again as it opens.
    app.dispatch(Action::SelectRoom("discord:10:22".into()));
    assert_eq!(app.held_unread, None);
}

#[test]
fn a_channel_whose_new_messages_dont_show_reads_once_its_newest_came() {
    let general = "discord:10:21";
    let latest = |history| {
        Event::Room(RoomEvent::HistoryLoaded {
            room: general.into(),
            direction: Direction::Latest,
            history,
        })
    };
    let reads = |effects: &[Effect]| {
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. })) if room == general))
    };
    let mut app = connected();
    // Discord's newest message is 104, deleted, of a kind Icebreak doesn't
    // show or hidden as blocked.
    app.apply(unread_channel(true, 103));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom(general.into()));
    // The backend answers the messages around the last read one from
    // what it kept, which reaches it.
    app.apply(window(general, Direction::Around, true));
    app.dispatch(Action::Reading(true));
    // What was kept on disk shows first; newer messages may come with the
    // newest page.
    let effects = app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=103, &[])),
    }));
    assert!(!reads(&effects));
    assert!(!reads(&app.apply(latest(History::Failed))));
    assert!(!reads(&app.dispatch(Action::Reading(true))));

    // The newest page came with nothing new: no divider, and the channel reads.
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=103, &[])),
    }));
    let effects = app.apply(latest(History::Loaded {
        start: false,
        present: true,
    }));
    assert!(reads(&effects));
    assert_eq!(app.state.first_unread, None);
    assert!(app.state.caught_up);

    // When it brings new messages, the divider goes above them as before,
    // and the view goes there first.
    app.dispatch(Action::SelectRoom("discord:10:22".into()));
    app.apply(unread_channel(true, 103));
    app.dispatch(Action::SelectRoom(general.into()));
    // The backend answers the messages around the last read one from
    // what it kept, which reaches it.
    app.apply(window(general, Direction::Around, true));
    app.dispatch(Action::Reading(true));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: general.into(),
        messages: timeline(discord_messages(95..=106, &[])),
    }));
    let effects = app.apply(latest(History::Loaded {
        start: false,
        present: true,
    }));
    assert!(!reads(&effects));
    assert_eq!(app.state.first_unread.as_deref(), Some("d:104"));
}
