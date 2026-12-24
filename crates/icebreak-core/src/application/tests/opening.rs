//! A conversation chosen in the window shows only once its messages are here;
//! until then what was on screen stays.

use super::*;
use icebreak_protocol::chat::{Direction, History};

const NEWS: &str = "discord:10:22";
const GENERAL: &str = "discord:10:21";
const ANNIE: &str = "discord:@me:30";
const HIKERS: &str = "discord:@me:31";

fn rows(room: &str, ids: std::ops::RangeInclusive<u64>) -> Event {
    Event::Room(RoomEvent::Timeline {
        room: room.into(),
        messages: timeline(ids.map(|id| message(&format!("d:{id}"), false)).collect()),
    })
}

/// The window on a server, with #news on screen and #general unread since
/// `d:103`.
fn with_news() -> Application {
    let mut app = connected();
    app.apply(unread::unread_channel(true, 103));
    app.dispatch(Action::Open(NEWS.into()));
    app.apply(window(NEWS, Direction::Latest, true));
    app.apply(rows(NEWS, 1..=2));
    app.waits_to_show = true;
    shows(&app, NEWS, 2);
    app
}

/// The window, with Annie's DM on screen.
fn with_annie() -> Application {
    let mut app = direct_messages::discord_dms(vec![]);
    app.waits_to_show = true;
    app.dispatch(Action::Open(ANNIE.into()));
    app.apply(window(ANNIE, Direction::Latest, true));
    app.apply(rows(ANNIE, 1..=3));
    shows(&app, ANNIE, 3);
    app
}

#[track_caller]
fn shows(app: &Application, room: &str, messages: usize) {
    assert_eq!(app.state.selected.as_deref(), Some(room));
    assert_eq!(app.state.messages.len(), messages);
    assert!(app.state.opening.is_none());
}

/// What's on screen stays, while `to` is the one chosen.
#[track_caller]
fn waits(app: &Application, on_screen: &str, messages: usize, to: &str) {
    assert_eq!(app.state.selected.as_deref(), Some(on_screen));
    assert_eq!(app.state.messages.len(), messages);
    assert_eq!(app.state.chosen(), Some(to));
}

fn opens(effects: &[Effect]) -> Vec<&str> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Backend(Command::Room(RoomCommand::Open(room))) => Some(room.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_dm_shows_with_its_messages_and_never_before() {
    let mut app = with_annie();
    let effects = app.dispatch(Action::SelectRoom(HIKERS.into()));
    assert_eq!(opens(&effects), [HIKERS]);
    waits(&app, ANNIE, 3, HIKERS);
    // Its rows alone may still be short of what's coming, and so may a page
    // that says nothing of them.
    app.apply(rows(HIKERS, 10..=14));
    waits(&app, ANNIE, 3, HIKERS);
    let effects = app.apply(window(HIKERS, Direction::Latest, true));
    assert_eq!(opens(&effects), Vec::<&str>::new(), "asked for once");
    shows(&app, HIKERS, 5);
    // The other way round, for a page that comes first.
    app.dispatch(Action::SelectRoom(ANNIE.into()));
    app.apply(window(ANNIE, Direction::Latest, true));
    waits(&app, HIKERS, 5, ANNIE);
    app.apply(rows(ANNIE, 1..=3));
    shows(&app, ANNIE, 3);
}

#[test]
fn a_second_click_takes_over_and_the_same_one_asks_once() {
    let mut app = with_news();
    app.dispatch(Action::SelectRoom(GENERAL.into()));
    waits(&app, NEWS, 2, GENERAL);
    assert!(opens(&app.dispatch(Action::SelectRoom(GENERAL.into()))).is_empty());
    assert_eq!(
        opens(&app.dispatch(Action::SelectRoom(NEWS.into()))),
        [NEWS]
    );
    // What comes late of the one passed over shows nowhere.
    app.apply(window(GENERAL, Direction::Around, false));
    app.apply(rows(GENERAL, 90..=120));
    waits(&app, NEWS, 2, NEWS);
    app.apply(window(NEWS, Direction::Latest, true));
    app.apply(rows(NEWS, 1..=3));
    shows(&app, NEWS, 3);
}

#[test]
fn choosing_the_one_on_screen_again_stays_there() {
    let mut app = with_annie();
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    app.dispatch(Action::SelectRoom(ANNIE.into()));
    assert_eq!(app.state.chosen(), Some(ANNIE));
    app.apply(window(HIKERS, Direction::Latest, true));
    app.apply(rows(HIKERS, 1..=2));
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
}

#[test]
fn an_unread_channel_waits_for_the_messages_around_its_divider() {
    let mut app = with_news();
    app.dispatch(Action::SelectRoom(GENERAL.into()));
    app.apply(rows(GENERAL, 180..=200));
    app.apply(window(GENERAL, Direction::Latest, true));
    // The newest page isn't where it goes.
    waits(&app, NEWS, 2, GENERAL);
    app.apply(window(GENERAL, Direction::Around, false));
    app.apply(rows(GENERAL, 90..=115));
    shows(&app, GENERAL, 26);
    assert_eq!(app.state.first_unread.as_deref(), Some("d:104"));
}

#[test]
fn a_conversation_that_cant_load_shows_and_says_so() {
    let mut app = with_annie();
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    app.apply(Event::Room(RoomEvent::HistoryLoaded {
        room: HIKERS.into(),
        direction: Direction::Latest,
        history: History::Failed,
    }));
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
    assert!(app.state.opening.is_none());
}

#[test]
fn a_dm_closed_while_on_its_way_leaves_what_was_on_screen() {
    let mut app = with_annie();
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    let listed = crate::application::discord_snapshot(&app).unwrap();
    let mut without = (*listed).clone();
    without.conversations = listed.conversations[..1].to_vec();
    let effects = app.apply(discord_event(without));
    // The backend had left it, so it's asked for again under what shows.
    assert_eq!(opens(&effects), [ANNIE]);
    waits(&app, ANNIE, 3, ANNIE);
    app.apply(window(ANNIE, Direction::Latest, true));
    app.apply(rows(ANNIE, 1..=3));
    shows(&app, ANNIE, 3);
}

#[test]
fn the_friends_page_stays_until_the_dm_chosen_from_it_shows() {
    let mut app = with_annie();
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    assert_eq!(app.state.dm_screen, Some(DmScreen::Friends));
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    assert_eq!(app.state.dm_screen, Some(DmScreen::Friends));
    assert_eq!(app.state.chosen(), Some(HIKERS));
    app.apply(window(HIKERS, Direction::Latest, true));
    app.apply(rows(HIKERS, 1..=2));
    assert_eq!(app.state.dm_screen, None);
    shows(&app, HIKERS, 2);
    // Back goes where it was chosen from.
    app.dispatch(Action::NavigateBack);
    assert_eq!(app.state.dm_screen, Some(DmScreen::Friends));
    // Chosen again while a DM is on its way, Friends stays.
    app.dispatch(Action::SelectRoom(ANNIE.into()));
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    assert!(app.state.opening.is_none());
    app.apply(window(ANNIE, Direction::Latest, true));
    app.apply(rows(ANNIE, 1..=3));
    assert_eq!(app.state.dm_screen, Some(DmScreen::Friends));
}

#[test]
fn typing_ahead_shows_the_conversation_it_goes_to() {
    let mut app = with_annie();
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    let effects = app.dispatch(Action::ShowOpening);
    assert!(opens(&effects).is_empty(), "it was asked for already");
    shows(&app, HIKERS, 0);
    app.apply(window(HIKERS, Direction::Latest, true));
    app.apply(rows(HIKERS, 1..=2));
    shows(&app, HIKERS, 2);
}

#[test]
fn a_jump_waits_for_the_messages_around_it() {
    let mut app = with_annie();
    app.dispatch(Action::JumpInRoom {
        room: HIKERS.into(),
        item: "d:50".into(),
    });
    waits(&app, ANNIE, 3, HIKERS);
    app.apply(window(HIKERS, Direction::Latest, true));
    app.apply(rows(HIKERS, 80..=90));
    waits(&app, ANNIE, 3, HIKERS);
    app.apply(window(HIKERS, Direction::Around, false));
    app.apply(rows(HIKERS, 45..=55));
    shows(&app, HIKERS, 11);
}

#[test]
fn a_row_pointed_at_is_loaded_ahead_but_not_the_one_open() {
    let ahead = |room: &str| Action::Prefetch {
        place: Ahead::Room(room.into()),
        sure: false,
    };
    let mut app = with_annie();
    assert!(matches!(
        app.dispatch(ahead(HIKERS)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Prefetch { room, sure: false, .. }))] if room == HIKERS
    ));
    assert!(app.dispatch(ahead(ANNIE)).is_empty());
    assert!(app.dispatch(ahead("discord:@me:9")).is_empty());
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE), "nothing moves");
}

#[test]
fn a_short_conversation_shows_from_its_start() {
    let mut app = with_annie();
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    app.apply(rows(HIKERS, 1..=2));
    app.apply(Event::Room(RoomEvent::HistoryLoaded {
        room: HIKERS.into(),
        direction: Direction::Latest,
        history: History::Loaded {
            start: true,
            present: true,
        },
    }));
    shows(&app, HIKERS, 2);
    assert!(app.state.history_start, "nothing earlier is asked for");
}

#[test]
fn a_server_pointed_at_loads_the_channel_it_opens_on() {
    let place = |navigation: Navigation, sure: bool| Action::Prefetch {
        place: Ahead::Place(navigation),
        sure,
    };
    let server = || Navigation::Server("discord:10".into());
    let mut app = with_news();
    assert!(app.dispatch(place(server(), true)).is_empty(), "it's open");
    // Without a DM left open, Home is the friends list.
    let home = place(Navigation::DirectMessages, false);
    assert!(app.dispatch(home).is_empty());

    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    let effects = app.dispatch(place(server(), true));
    assert!(
        matches!(
            effects.as_slice(),
            [Effect::Backend(Command::Room(RoomCommand::Prefetch { room, sure: true, .. }))]
                if room == NEWS
        ),
        "the one left open there"
    );
}
