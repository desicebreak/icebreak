use super::*;
use icebreak_app_state::state::activity_panel::FEED_IDLE_MS;
use icebreak_discord_text::discord::{room_id, server_id};
use icebreak_model::chat::*;

/// An application showing a server's channel, connected to Discord.
fn in_a_channel() -> Application {
    let mut app = new_application();
    app.state.discord_mut().online = true;
    let room = ChatRoom {
        id: room_id("1", "2"),
        ..preview_room("x", "general", false, 3)
    };
    app.state.selected = Some(room.id.clone());
    app.state.rooms = [Arc::new(room)].into();
    app
}

fn asks_for_feed(effects: &[Effect]) -> bool {
    effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::Backend(Command::People(PeopleCommand::ActivityFeed))
        )
    })
}

fn entry(author: &str) -> FeedEntry {
    FeedEntry {
        author: author.into(),
        kind: icebreak_discord_proto::activity_feed::Kind::Game,
        title: "Factorio".into(),
        picture: None,
        live: true,
        expires_ms: None,
        at_ms: 0,
        hours: None,
        tracks: None,
        streak: None,
    }
}

#[test]
fn asks_once_until_the_feed_is_due_again() {
    let mut app = in_a_channel();
    assert!(asks_for_feed(&app.ask_activity()));
    assert!(!asks_for_feed(&app.ask_activity()), "one is on its way");
    assert!(!asks_for_feed(&app.show_activity_feed(Arc::default())));
    assert!(!asks_for_feed(&app.ask_activity()), "not due yet");
    assert!(asks_for_feed(&app.activity_feed_due()));
}

#[test]
fn waits_while_it_could_not_be_seen() {
    let mut app = in_a_channel();
    app.window_focused(false);
    assert!(!asks_for_feed(&app.ask_activity()), "out of focus");
    assert!(asks_for_feed(&app.window_focused(true)));
    app.show_activity_feed(Arc::default());

    let long_ago = icebreak_text::clock::now_ms() - FEED_IDLE_MS - 1;
    app.feed_quiet_since(Some(long_ago));
    assert!(!asks_for_feed(&app.activity_feed_due()), "long idle");
    assert!(asks_for_feed(&app.feed_quiet_since(None)));
    app.show_activity_feed(Arc::default());

    app.state.discord_mut().online = false;
    assert!(!asks_for_feed(&app.activity_feed_due()), "disconnected");
    app.state.discord_mut().online = true;
    assert!(asks_for_feed(&app.ask_activity()));
    app.show_activity_feed(Arc::default());

    app.set_activity_cards_hidden(true);
    assert!(
        !asks_for_feed(&app.activity_feed_due()),
        "hidden, feed held"
    );
    assert!(asks_for_feed(&app.set_activity_cards_hidden(false)));
}

#[test]
fn hidden_cards_still_fetch_a_first_feed_for_their_count() {
    let mut app = in_a_channel();
    app.set_activity_cards_hidden(true);
    assert!(asks_for_feed(&app.ask_activity()));
}

#[test]
fn away_from_servers_only_the_first_feed_is_asked_for() {
    let mut app = in_a_channel();
    let dm = ChatRoom {
        id: room_id("@me", "3"),
        direct: true,
        ..preview_room("x", "Bob", true, 3)
    };
    app.state.selected = Some(dm.id.clone());
    app.state.rooms = [Arc::new(dm)].into();
    assert!(asks_for_feed(&app.ask_activity()));
    assert!(app.show_activity_feed(vec![entry("7")].into()).is_empty());
    assert!(app.activity_feed_due().is_empty());
}

#[test]
fn asks_who_may_show_once_per_room_and_feed() {
    let mut app = in_a_channel();
    app.ask_activity();
    let entries: Arc<[FeedEntry]> = vec![entry("7"), entry("5"), entry("7")].into();
    let effects = app.show_activity_feed(entries.clone());
    let [Effect::Backend(Command::People(PeopleCommand::ActivityPeople { room, users }))] =
        &effects[..]
    else {
        panic!("should ask who may show");
    };
    assert_eq!(*room, room_id("1", "2"));
    let users: Vec<&str> = users.iter().map(|user| &**user).collect();
    assert_eq!(users, ["5", "7"]);
    assert!(app.ask_activity().is_empty(), "asked already");

    app.activity_feed_due();
    assert_eq!(
        app.show_activity_feed(entries).len(),
        1,
        "a new feed asks again"
    );
}

#[test]
fn an_answer_for_another_room_or_account_is_dropped() {
    let mut app = in_a_channel();
    app.show_activity_people(room_id("1", "9"), Arc::default());
    assert!(app.state.activity_people.is_none());
    app.show_activity_people(room_id("1", "2"), Arc::default());
    assert!(app.state.activity_people.is_some());

    assert!(asks_for_feed(&app.ask_activity()));
    app.forget_activity_feed();
    assert!(app.state.activity_people.is_none());
    app.show_activity_feed(vec![entry("7")].into());
    assert!(app.state.activity_feed.is_empty(), "the old account's");
}

#[test]
fn a_channel_on_its_way_shows_with_its_panel() {
    let mut app = in_a_channel();
    let next = room_id("9", "3");
    app.state.rooms.push(Arc::new(ChatRoom {
        id: next.clone(),
        network: Network::Discord,
        ..preview_room("y", "lobby", false, 3)
    }));
    let server = server_id("9");
    app.state.servers.push(Arc::new(ChatServer {
        id: server.clone(),
        channels: vec![next.clone()],
        discord: true,
        ..Default::default()
    }));
    app.show_activity_people(room_id("1", "2"), Arc::default());
    app.state.activity_feed = vec![entry("7")].into();
    app.waits_to_show = true;
    let shown = |app: &Application| {
        app.state
            .activity_people
            .as_ref()
            .map(|(room, _)| room.clone())
    };
    let before = shown(&app);

    app.state.navigation = Navigation::Server(server);
    let effects = app.select(next.clone());
    assert!(app.state.opening.is_some(), "it waits for its messages");
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::People(PeopleCommand::ActivityPeople { room, .. })) if *room == next
        )),
        "asked for as it's chosen"
    );
    app.show_activity_people(next.clone(), Arc::default());
    assert_eq!(shown(&app), before, "the panel on screen stays");
    app.show_opening();
    assert_eq!(shown(&app), Some(next));
}
