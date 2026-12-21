use super::*;
use icebreak_model::capability::Capability;

#[test]
fn a_cross_server_link_does_not_read_the_servers_remembered_forum() {
    let mut app = connected();
    let server = "discord:20";
    let forum = "discord:20:21";
    let target = "discord:20:22";
    app.state.servers.push(Arc::new(ChatServer {
        id: server.into(),
        channels: vec![forum.into(), target.into()],
        discord: true,
        ..Default::default()
    }));
    let room = (*app.state.rooms[0]).clone();
    for id in [forum, target] {
        app.state.rooms.push(Arc::new(ChatRoom {
            id: id.into(),
            direct: false,
            forum: id == forum,
            unread: u64::from(id == forum),
            network: Network::Discord,
            ..room.clone()
        }));
    }
    app.last_selected
        .insert(Navigation::Server(server.into()), forum.into());
    let effects = app.dispatch(Action::Open(target.into()));
    assert_eq!(app.state.selected.as_deref(), Some(target));
    assert!(!effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. })) if room == forum
    )));
}

#[test]
#[cfg(feature = "discord")]
fn a_cross_server_link_still_offers_the_servers_onboarding() {
    let mut app = connected();
    app.state.discord_mut().online = true;
    let server = "discord:30";
    let target = "discord:30:31";
    app.state.servers.push(Arc::new(ChatServer {
        id: server.into(),
        channels: vec![target.into()],
        discord: true,
        onboarding_needed: true,
        ..Default::default()
    }));
    let room = (*app.state.rooms[0]).clone();
    app.state.rooms.push(Arc::new(ChatRoom {
        id: target.into(),
        direct: false,
        network: Network::Discord,
        ..room
    }));
    app.dispatch(Action::Open(target.into()));
    assert_eq!(app.state.selected.as_deref(), Some(target));
    assert_eq!(
        app.state
            .pending_server_onboarding()
            .map(|known| known.id.as_str()),
        Some(server)
    );
}

#[test]
#[cfg(feature = "discord")]
fn discord_servers_say_what_this_account_may_do() {
    use icebreak_model::chat::Permission;
    let app = discord_server();
    let roles = app.server_roles("discord:10");
    let listed: Vec<_> = roles
        .iter()
        .map(|role| (role.name.as_str(), role.managed))
        .collect();
    assert_eq!(listed, [("Bot", true), ("Mods", false), ("Helpers", false)]);
    assert_eq!(roles[1].color, Some(0x3498db));
    assert_eq!(
        app.server_roles("discord:10:11"),
        roles,
        "a channel's server"
    );

    assert!(app.may("discord:10", Permission::Kick));
    assert!(app.may("discord:10", Permission::ManageRoles));
    assert!(!app.may("discord:10", Permission::Ban));
    assert!(app.may("discord:10:11", Permission::SendMessages));
    assert!(
        !app.may("discord:10:12", Permission::SendMessages),
        "#news's overwrite"
    );
    assert!(!app.may("discord:@me:30", Permission::Kick));
    assert!(!app.may("discord:20", Permission::ViewChannel), "unknown");

    assert!(app.outranks("discord:10", "2", &["30".into()]));
    assert!(!app.outranks("discord:10", "3", &["40".into()]));
    assert!(!app.outranks("discord:10", "99", &[]), "the owner");
    assert!(!app.outranks("discord:10", "1", &[]), "herself");
    assert!(app.may_grant("discord:10", "30"));
    assert!(!app.may_grant("discord:10", "20"), "her own level");
    assert!(!app.may_grant("discord:10", "40"), "managed");
    assert!(!app.may_grant("discord:10", "10"), "@everyone");
}

#[test]
#[cfg(feature = "discord")]
fn discord_servers_and_channels_say_how_they_notify() {
    let app = discord_server();
    let server = app.server_notifications("discord:10").unwrap();
    assert_eq!(
        server.own,
        icebreak_model::chat::Notifications {
            muted: false,
            muted_until: None,
            level: None,
            inherited: icebreak_model::chat::NotifyLevel::Mentions,
        },
        "the server's default"
    );
    assert!(server.hide_muted && server.suppress_roles && !server.suppress_everyone);
    let news = app.notifications("discord:10:12").unwrap();
    assert!(news.muted && news.muted_until.is_some());
    assert_eq!(news.level, Some(icebreak_model::chat::NotifyLevel::Nothing));
    assert_eq!(
        news.inherited,
        icebreak_model::chat::NotifyLevel::All,
        "its category's"
    );
    let general = app.notifications("discord:10:11").unwrap();
    assert_eq!(
        (general.muted, general.level, general.inherited),
        (false, None, icebreak_model::chat::NotifyLevel::All)
    );
    let category = app.notifications("discord:10:4").unwrap();
    assert_eq!(
        (category.level, category.inherited),
        (
            Some(icebreak_model::chat::NotifyLevel::All),
            icebreak_model::chat::NotifyLevel::Mentions
        )
    );
    assert!(app.server_notifications("discord:10:11").is_none());
    assert!(app.notifications("discord:20").is_none());

    // A muted channel shows faint.
    let muted = |id: &str| {
        app.state
            .rooms
            .iter()
            .find(|room| room.id == id)
            .unwrap()
            .muted
    };
    assert!(muted("discord:10:12"));
    assert!(!muted("discord:10:11"));
}

#[test]
#[cfg(feature = "discord")]
fn discord_notification_changes_go_to_servers_and_channels() {
    use icebreak_model::chat::{Muting, NotificationChange};
    let mut app = discord_server();
    let mut change = |place: &str, change| {
        app.dispatch(Action::Place(PlaceAction::ChangeNotifications {
            place: place.into(),
            change,
        }))
    };
    let mute = NotificationChange::Mute(Muting::Minutes(15));
    assert!(matches!(
        change("discord:10", mute).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Notifications { place, change }))]
            if place == "discord:10" && *change == mute
    ));
    assert_eq!(
        change("discord:10:11", NotificationChange::Level(None)).len(),
        1
    );
    assert_eq!(
        change("discord:10", NotificationChange::HideMuted(false)).len(),
        1
    );
    assert!(
        change("discord:10:11", NotificationChange::SuppressRoles(true)).is_empty(),
        "the server's own"
    );
    assert!(
        change("discord:@me:30", mute).is_empty(),
        "a DM mutes from its menu"
    );
    assert!(change("!room:example.org", mute).is_empty());
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Connecting,
        ..Default::default()
    }));
    assert!(
        app.dispatch(Action::Place(PlaceAction::ChangeNotifications {
            place: "discord:10".into(),
            change: mute,
        }))
        .is_empty(),
        "while Discord is away"
    );
}

#[test]
#[cfg(feature = "discord")]
fn a_server_set_to_hide_muted_channels_lists_only_those_it_needs() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    let listed = |app: &Application| {
        app.state
            .scoped_rooms()
            .map(|room| room.name.clone())
            .collect::<Vec<_>>()
    };
    // #news is muted; #memes is too, but mentions her.
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    assert_eq!(listed(&app), ["general", "memes", "Lounge"]);
    // The open one stays.
    app.dispatch(Action::SelectRoom("discord:10:12".into()));
    assert_eq!(listed(&app), ["general", "news", "memes", "Lounge"]);
}

#[test]
#[cfg(feature = "discord")]
fn server_channels_list_their_pins_and_search_them() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    let general = "discord:10:11".to_owned();
    app.dispatch(Action::SelectRoom(general.clone()));
    assert!(matches!(
        app.dispatch(Action::ShowPins(true)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Pins { room }))] if *room == general
    ));
    // A search looks through the whole server, as Discord's does.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::Search("plan".into()))).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Search { place, offset: 0, .. }))]
            if place == "discord:10"
    ));
    // A voice channel has neither.
    app.dispatch(Action::Open("discord:10:14".into()));
    assert!(
        app.state
            .conversation_that(|can| can.contains(Capability::Pins))
            .is_none()
    );
    assert!(app.dispatch(Action::ShowPins(true)).is_empty());
}

#[test]
#[cfg(feature = "discord")]
fn recent_mentions_come_newest_first_for_their_filter_up_to_a_hundred() {
    use icebreak_model::chat::MentionsQuery;
    let mut app = discord_server();
    let all = MentionsQuery::default();
    assert!(matches!(
        app.dispatch(Action::LoadRecentMentions(all.clone())).as_slice(),
        [Effect::Backend(Command::Room(
            RoomCommand::RecentMentions(query)
        ))] if *query == all
    ));
    let said = |id: u64, timestamp: u64| ChatMessage {
        id: format!("d:{id}"),
        item: format!("d:{id}"),
        timestamp,
        ..Default::default()
    };
    let room = "discord:10:11".to_owned();
    let came = |app: &mut Application, query: &MentionsQuery, ids: &[u64]| {
        app.apply(Event::Room(RoomEvent::RecentMentions {
            query: query.clone(),
            result: Ok(ids.iter().map(|&id| (room.clone(), said(id, id))).collect()),
        }));
    };
    let listed = |app: &Application| {
        app.state
            .recent_mentions
            .iter()
            .map(|(_, message)| message.item.clone())
            .collect::<Vec<_>>()
    };
    came(&mut app, &all, &[2, 1]);
    assert_eq!(listed(&app), ["d:2", "d:1"]);
    // An answer takes the place of the one before, as Discord's first
    // page does.
    came(&mut app, &all, &[3, 2]);
    assert_eq!(listed(&app), ["d:3", "d:2"]);
    // A narrower filter keeps what is listed until its answer comes, which
    // the view filters meanwhile.
    let quiet = MentionsQuery {
        everyone: false,
        ..all.clone()
    };
    let _ = app.dispatch(Action::LoadRecentMentions(quiet.clone()));
    assert_eq!(listed(&app), ["d:3", "d:2"]);
    // An answer to the filter before is dropped.
    came(&mut app, &all, &[9]);
    assert_eq!(listed(&app), ["d:3", "d:2"]);
    came(&mut app, &quiet, &[3]);
    assert_eq!(listed(&app), ["d:3"]);
    // A wider one, or another server, lets them go until its answer.
    let _ = app.dispatch(Action::LoadRecentMentions(all.clone()));
    assert!(listed(&app).is_empty());
    came(&mut app, &all, &[3, 2]);
    let here = MentionsQuery {
        server: Some("discord:10".into()),
        ..all
    };
    let _ = app.dispatch(Action::LoadRecentMentions(here));
    assert_eq!(listed(&app), ["d:3", "d:2"], "one server is narrower");
    let _ = app.dispatch(Action::LoadRecentMentions(MentionsQuery {
        server: Some("discord:20".into()),
        ..all
    }));
    assert!(listed(&app).is_empty(), "another server");
    // Only the newest hundred stay.
    let _ = app.dispatch(Action::LoadRecentMentions(all.clone()));
    let many: Vec<u64> = (4..=200).rev().collect();
    came(&mut app, &all, &many);
    let kept = listed(&app);
    assert_eq!(kept.len(), icebreak_app_state::RECENT_MENTIONS);
    assert_eq!(kept[0], "d:200");
    assert_eq!(kept[95], "d:105");
}

#[test]
#[cfg(feature = "discord")]
fn server_channels_and_categories_offer_their_notifications() {
    let app = discord_server();
    let notifying = [MenuChoice::ChannelMute, MenuChoice::ChannelNotifications];
    let offers = |id: &str| {
        let choices = app.state.menu_choices(id);
        notifying.iter().all(|choice| choices.contains(choice))
    };
    assert!(offers("discord:10:11"));
    assert!(
        offers("discord:10:12"),
        "a channel muted with its own level"
    );
    assert!(!offers("discord:10:14"), "a voice channel");
    assert_eq!(
        app.state.menu_choices("discord:10:4"),
        notifying,
        "a category, by the room id its heading's menu names"
    );
    assert!(!offers("discord:10"), "the server");
    assert!(app.state.menu_choices("discord:20:4").is_empty(), "unknown");
    assert_eq!(
        app.category_of("discord:10:11").as_deref(),
        Some("discord:10:4")
    );
    assert_eq!(
        app.category_of("discord:10:4"),
        None,
        "a category is in none"
    );
    assert_eq!(app.category_of("discord:@me:30"), None);
}

#[test]
#[cfg(feature = "discord")]
fn the_open_channel_keeps_its_topic_till_another_opens() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    let topic = Arc::new(icebreak_model::chat::Topic {
        body: "Plans, and **rules**".into(),
        ..Default::default()
    });
    app.apply(Event::Room(RoomEvent::Topic {
        room: "discord:10:13".into(),
        topic: Some(topic.clone()),
    }));
    assert!(app.state.topic.is_none(), "another channel's");
    app.apply(Event::Room(RoomEvent::Topic {
        room: "discord:10:11".into(),
        topic: Some(topic.clone()),
    }));
    assert!(
        app.state
            .topic
            .as_ref()
            .is_some_and(|shown| Arc::ptr_eq(shown, &topic))
    );
    app.apply(Event::Room(RoomEvent::Topic {
        room: "discord:10:11".into(),
        topic: None,
    }));
    assert!(app.state.topic.is_none(), "taken away");
    app.apply(Event::Room(RoomEvent::Topic {
        room: "discord:10:11".into(),
        topic: Some(topic),
    }));
    app.dispatch(Action::SelectRoom("discord:10:13".into()));
    assert!(app.state.topic.is_none());
}
