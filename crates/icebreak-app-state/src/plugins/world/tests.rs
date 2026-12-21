//! Tests of the published views.

use super::*;

fn participant(person: &str, local: bool) -> icebreak_model::voice::Participant {
    icebreak_model::voice::Participant {
        id: person.to_owned(),
        user: person.to_owned(),
        person: person.to_owned(),
        local,
        muted: false,
        deafened: false,
        server_muted: false,
        server_deafened: false,
        speaking: !local,
        speaking_blocked: false,
        connected: true,
        problem: None,
        streaming: !local,
        video: None,
        avatar: None,
    }
}

#[test]
fn the_call_reads_as_the_panel_shows_it_and_is_capped() {
    assert_eq!(
        voice_view(&icebreak_model::voice::State::default()),
        None,
        "outside a call there is none"
    );
    let mut state = icebreak_model::voice::State {
        phase: icebreak_model::voice::Phase::Connected,
        room: Some("discord:1/2".to_owned()),
        name: "General".to_owned(),
        muted: true,
        ..icebreak_model::voice::State::default()
    };
    state.participants = (0..150)
        .map(|at| participant(&format!("person-{at}"), at == 0))
        .collect();
    let view = voice_view(&state).expect("a call");
    assert_eq!(view.phase, "connected");
    assert!(view.muted && !view.deafened);
    assert_eq!(
        view.people.len(),
        icebreak_plugin_api::call::VoiceView::MAX_PEOPLE
    );
    assert!(view.people[0].own && !view.people[0].speaking);
    assert!(view.people[1].speaking && view.people[1].streaming);
    assert!(
        serde_json::to_vec(&view).expect("JSON").len() < icebreak_plugin_api::frame::MAX_FRAME / 8,
        "a full call is far under one frame"
    );
    state.phase = icebreak_model::voice::Phase::Leaving;
    assert_eq!(voice_view(&state), None, "a call being left is over");
}
use icebreak_model::chat::{ChatMessage, Presence};
use std::sync::Arc;

/// A room as the sidebar lists it, which is what the application publishes.
fn room(id: &str, name: &str) -> RoomView {
    RoomView {
        id: id.to_owned(),
        name: name.to_owned(),
        network: if id.starts_with("discord:") {
            icebreak_plugin_api::event::Network::new("discord")
        } else {
            icebreak_plugin_api::event::Network::new("matrix")
        },
        server: room_server(id),
        dm: false,
        group: false,
        nsfw: false,
        category: false,
        category_id: None,
        category_name: None,
        voice: Vec::new(),
        unread: 0,
        mentions: 0,
        muted: false,
        kind: String::new(),
        parent: None,
        user_limit: None,
        locked: false,
        read_only: false,
        members: Vec::new(),
        collapsed: false,
        category_collapsed: false,
    }
}

fn message(id: &str, body: &str) -> Arc<ChatMessage> {
    Arc::new(ChatMessage {
        id: id.to_owned(),
        item: id.to_owned(),
        sender: "person-1".to_owned(),
        author: "Ann".to_owned(),
        body: body.to_owned(),
        timestamp: 1_700_000_000,
        ..ChatMessage::default()
    })
}

fn world() -> World {
    let world = World::new("0.3.0");
    world.publish_account(
        Some("person-1"),
        Some("Ann"),
        Some("ann"),
        None,
        Some("online"),
        false,
    );
    world.publish_lists(
        1,
        vec![
            room("discord:1:2", "general"),
            room("!matrix:example", "Matrix room"),
        ],
    );
    world.publish_selected(Some("discord:1:2"));
    world
}

#[test]
fn the_account_and_the_lists_answer_as_the_application_knows_them() {
    let world = world();
    assert_eq!(world.app().version, "0.3.0");
    let me = world.me().expect("the account");
    assert_eq!(me.id, "person-1");
    assert_eq!(me.name, "Ann");
    assert_eq!(me.username.as_deref(), Some("ann"));

    let selected = world.selected().expect("the open room");
    assert_eq!(selected.id, "discord:1:2");
    assert_eq!(
        selected.server.as_deref(),
        Some("1"),
        "a channel names its server"
    );
    assert!(!selected.dm);

    let matrix = world.room("!matrix:example").expect("the other one");
    assert_eq!(matrix.server, None, "a Matrix room is nobody's channel");
    assert_eq!(world.rooms(Some(1), &|id| id == "matrix"), vec![matrix]);
    assert_eq!(
        world.rooms(None, &|_| true).len(),
        2,
        "the list is what the sidebar lists"
    );
    assert!(world.room("discord:9:9").is_none());
    assert_eq!(
        world.rooms(Some(1), &|_| true).len(),
        1,
        "a plugin's own limit is kept"
    );
}

#[test]
fn the_timeline_answers_a_page_and_one_message() {
    let world = world();
    let mut hooked = (*message("3", "three")).clone();
    hooked.webhook = true;
    let timeline = Arc::new(vec![
        message("1", "one"),
        message("2", "two"),
        Arc::new(hooked),
    ]);
    world.publish_timeline("discord:1:2", &timeline);

    let history = world
        .history("discord:1:2", None, None)
        .expect("the open room");
    let bodies: Vec<&str> = history.iter().map(|view| view.body.as_str()).collect();
    assert_eq!(bodies, ["one", "two", "three"], "the page is oldest first");
    assert_eq!(history[0].at, 1_700_000_000_000, "a time is milliseconds");
    assert_eq!(history[0].author.id, "person-1");
    let webhooks: Vec<bool> = history.iter().map(|view| view.webhook).collect();
    assert_eq!(
        webhooks,
        [false, false, true],
        "a webhook's message says so"
    );

    let page = world
        .history("discord:1:2", Some("3"), Some(10))
        .expect("the open room");
    assert_eq!(page.len(), 2, "`before` stops at the message it names");
    // As call.rs says: the newest `limit`, still oldest first.
    let newest: Vec<String> = world
        .history("discord:1:2", None, Some(2))
        .expect("the open room")
        .into_iter()
        .map(|view| view.body)
        .collect();
    assert_eq!(newest, ["two", "three"], "the newest two, the newest last");
    assert_eq!(
        world.history("discord:1:3", None, None),
        None,
        "the application keeps one timeline, and it says so"
    );
    assert_eq!(
        world.message("discord:1:2", "2").map(|view| view.body),
        Some("two".to_owned())
    );
    assert!(world.message("discord:1:2", "9").is_none());
}

#[test]
fn a_page_stops_at_one_frame_rather_than_being_cut() {
    let world = world();
    let long = "x".repeat(64 << 10);
    let timeline: Vec<Arc<ChatMessage>> = (0..MAX_MESSAGES * 2)
        .map(|index| message(&index.to_string(), &long))
        .collect();
    world.publish_timeline("discord:1:2", &Arc::new(timeline));
    let page = world
        .history("discord:1:2", None, None)
        .expect("the open room");
    let bytes = serde_json::to_string(&page).expect("it serializes").len();
    assert!(page.len() < MAX_MESSAGES, "the cap stops the page first");
    assert!(bytes <= ANSWER_BYTES, "{bytes} fits one frame");
}

#[test]
fn a_member_is_answered_only_for_the_server_open() {
    let world = world();
    let member = ChatMember {
        id: "person-2".to_owned(),
        bot: false,
        name: "Bo".to_owned(),
        username: Some("bo".to_owned()),
        role: icebreak_model::chat::Role::Member,
        avatar: Some("https://cdn.discordapp.com/avatars/2/a.png".to_owned()),
        decoration: None,
        nameplate: None,
        style: None,
        group: None,
        group_icon: None,
        role_icon: None,
        presence: Some(Presence::DoNotDisturb),
        color_end: None,
        color: Some(0x00ff00),
        activity: Some("Listening to something".to_owned()),
        activities: icebreak_model::chat::Activities::default(),
        roles: Arc::from(vec!["7".to_owned()]),
        timed_out_until: None,
        tag: None,
        boosting_since: None,
    };
    world.publish_members("discord:1:2", &Arc::new(vec![member]));
    let found = world
        .member("1", "person-2")
        .open()
        .expect("the server is open")
        .expect("the member");
    assert_eq!(found.person.name, "Bo");
    assert_eq!(
        found.person.avatar.as_deref(),
        Some("https://cdn.discordapp.com/avatars/2/a.png"),
        "with the avatar an image cell can show"
    );
    assert_eq!(
        found.server.as_deref(),
        Some("1"),
        "the list says its server"
    );
    assert_eq!(found.roles, ["7"]);
    assert_eq!(found.presence.as_deref(), Some("dnd"));
    assert_eq!(found.colour, Some(0x00ff00));
    assert!(
        world.member("2", "person-2").open().is_none(),
        "another server's list isn't here"
    );
    assert_eq!(
        world
            .member("1", "person-9")
            .open()
            .expect("the server is open"),
        None
    );
    assert_eq!(
        world.person("person-2").map(|person| person.name),
        Some("Bo".to_owned())
    );
    assert_eq!(
        world.person("person-1").map(|person| person.own),
        Some(true),
        "the account itself is known without a member list"
    );
}

#[test]
fn a_body_raw_puts_mentions_back_as_discord_holds_them() {
    use icebreak_text::mention::{Mentioned, Target};
    let mention = |text: &str, target: Target, at: usize| Mentioned {
        text: text.to_owned(),
        target,
        color: None,
        at: vec![at],
    };
    let mut said = (*message("1", "hi @Bob and @Mods in #general, @everyone")).clone();
    said.mentions = vec![
        mention("@Bob", Target::User("11".into()), 3),
        mention("@Mods", Target::Role("20".into()), 12),
        mention("#general", Target::Channel("discord:1:30".into()), 21),
        mention("@everyone", Target::Everyone, 31),
    ];
    assert_eq!(
        raw_body(&said, "discord:1:2"),
        "hi <@11> and <@&20> in <#30>, @everyone"
    );
    assert_eq!(
        raw_body(&said, "!room:matrix.org"),
        said.body,
        "a Matrix body is what it is"
    );
    // An offset that no longer reads the name changes nothing.
    said.mentions[0].at = vec![0];
    assert!(raw_body(&said, "discord:1:2").starts_with("hi @Bob and <@&20>"));
}

/// One id per kind, whichever read hands it out: the person, the message
/// and its files from the timeline as a live event names them, the
/// account by its own id, and the older shapes still found.
#[test]
fn the_timeline_names_people_messages_and_files_as_every_surface_does() {
    let world = World::new("0.3.0");
    world.publish_account(Some("1111"), Some("Me"), None, None, None, true);
    world.publish_lists(1, vec![room("discord:1:2", "general")]);
    world.publish_selected(Some("discord:1:2"));
    let mut sent = (*message("n:9999", "mine")).clone();
    sent.item = "d:5555".to_owned();
    sent.sender = "discord:7777".to_owned();
    sent.attachments = vec![icebreak_model::chat::Attachment {
        from_embed: false,
        name: "a.png".into(),
        size: None,
        image: true,
        dimensions: None,
        preview: None,
        preview_failed: false,
        placement: icebreak_model::chat::Placement::Message,
        gif: None,
        spoiler: false,
        video: false,
        audio: false,
        url: None,
        description: None,
    }];
    let timeline = Arc::new(vec![message("d:4444", "before"), Arc::new(sent)]);
    world.publish_timeline("discord:1:2", &timeline);

    let view = world
        .message("discord:1:2", "d:5555")
        .expect("by its Discord id");
    assert_eq!(view.id, "d:5555", "never the row's nonce");
    assert_eq!(
        view.author.id, "7777",
        "the person as a live event names them"
    );
    assert_eq!(view.attachments[0].id, "d:5555:0");
    assert_eq!(
        world.message("discord:1:2", "5555").map(|view| view.id),
        Some("d:5555".to_owned()),
        "a bare id is the same message"
    );
    assert_eq!(
        world.message("discord:1:2", "n:9999").map(|view| view.id),
        Some("d:5555".to_owned()),
        "the nonce an older build gave still finds it"
    );
    let page = world
        .history("discord:1:2", Some("d:5555"), None)
        .expect("the open room");
    assert_eq!(page.len(), 1, "`before` by its Discord id");

    for shape in ["1111", "Discord"] {
        assert_eq!(
            world.person(shape).map(|me| (me.id, me.own)),
            Some(("1111".to_owned(), true)),
            "{shape}"
        );
    }
    assert_eq!(world.me().map(|me| me.id).as_deref(), Some("1111"));
}

#[test]
fn people_and_servers_are_found_by_the_shapes_plugins_kept() {
    let world = world();
    let member = ChatMember {
        id: "2222".to_owned(),
        bot: false,
        name: "Bo".to_owned(),
        username: None,
        role: icebreak_model::chat::Role::Member,
        avatar: None,
        decoration: None,
        nameplate: None,
        style: None,
        group: None,
        group_icon: None,
        role_icon: None,
        presence: None,
        color_end: None,
        color: None,
        activity: None,
        activities: icebreak_model::chat::Activities::default(),
        roles: Arc::from(Vec::new()),
        timed_out_until: None,
        tag: None,
        boosting_since: None,
    };
    world.publish_members("discord:1:2", &Arc::new(vec![member]));
    for shape in ["2222", "discord:2222", "<@2222>", "<@!2222>"] {
        assert_eq!(
            world.person(shape).map(|person| person.id).as_deref(),
            Some("2222"),
            "{shape}"
        );
        assert!(
            world
                .member("discord:1", shape)
                .open()
                .expect("the server is open")
                .is_some(),
            "{shape} in discord:1"
        );
    }
}

#[test]
fn a_body_raw_puts_custom_emoji_back_as_discord_holds_them() {
    let emoji = |text: &str, id: &str, animated: bool| icebreak_model::chat::CustomEmoji {
        text: text.to_owned(),
        id: id.to_owned(),
        animated,
        usable: true,
        picture: String::new(),
    };
    let mut said = (*message("1", "gg :pog: :dance: :pog:")).clone();
    said.emoji = vec![emoji(":pog:", "10", false), emoji(":dance:", "20", true)];
    assert_eq!(
        raw_body(&said, "discord:1:2"),
        "gg <:pog:10> <a:dance:20> <:pog:10>"
    );
}

#[test]
fn publishing_what_has_not_changed_replaces_nothing() {
    let world = world();
    let rooms = world.rooms(None, &|_| true);
    world.publish_selected(Some("discord:1:2"));
    assert_eq!(
        world.rooms(None, &|_| true),
        rooms,
        "the list is the one already held"
    );

    let timeline = Arc::new(vec![message("1", "one")]);
    world.publish_timeline("discord:1:2", &timeline);
    world.publish_timeline("discord:1:2", &timeline);
    assert_eq!(
        world
            .history("discord:1:2", None, None)
            .map(|page| page.len()),
        Some(1)
    );

    let other = Arc::new(vec![message("1", "one")]);
    world.publish_timeline("discord:1:2", &other);
    assert_eq!(
        world
            .history("discord:1:2", None, None)
            .map(|page| page.len()),
        Some(1),
        "a timeline that came anew is published"
    );
}

#[test]
fn a_theme_is_the_interfaces_until_it_says_otherwise() {
    let world = World::new("0.3.0");
    assert_eq!(world.app().theme_mode, "dark");
    world.publish_theme(false);
    assert_eq!(world.app().theme_mode, "light");
}

#[test]
fn a_posix_locale_becomes_a_language_tag() {
    assert_eq!(language_tag("en_GB.UTF-8"), "en-GB");
    assert_eq!(language_tag("de_DE@euro"), "de-DE");
    assert_eq!(language_tag("fr"), "fr");
    assert_eq!(language_tag("C.UTF-8"), "");
    assert_eq!(language_tag(""), "");
}
