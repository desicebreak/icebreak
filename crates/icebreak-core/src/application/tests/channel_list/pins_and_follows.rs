use super::*;

#[test]
fn server_channels_pin_to_the_top_as_discords_client_pins_them() {
    use MenuChoice::*;
    use icebreak_discord_proto::notifications::Override;
    let mut app = discord_server();
    assert_eq!(
        app.menu_choices("discord:10:11"),
        [
            AddFavorite,
            PinChannel,
            CopyLink,
            ChannelMute,
            ChannelNotifications,
            // Her role may manage its permissions.
            EditChannel,
            CopyId
        ],
        "pinning comes before the link, and notifications after"
    );
    assert!(
        app.menu_choices("discord:10:14").contains(&PinChannel),
        "a voice channel"
    );
    assert!(
        !app.menu_choices("discord:10:4").contains(&PinChannel),
        "a category"
    );
    assert!(
        app.dispatch(Action::Place(PlaceAction::PinChannel {
            room: "discord:10:11".into(),
            pinned: false,
        }))
        .is_empty(),
        "it isn't pinned"
    );

    // A channel without an override pins with the opt-in flag too; one with
    // keeps its other flags.
    let pin = |app: &mut Application, room: &str, pinned| {
        let effects = app.dispatch(Action::Place(PlaceAction::PinChannel {
            room: room.into(),
            pinned,
        }));
        match effects.as_slice() {
            [Effect::Backend(Command::Room(RoomCommand::PinChannel { room: sent, flags }))]
                if sent == room =>
            {
                *flags
            }
            other => panic!("{} effects", other.len()),
        }
    };
    assert_eq!(pin(&mut app, "discord:10:13", true), 6144);
    assert!(
        !app.channel_pinned("discord:10:13"),
        "not before Discord says so"
    );

    // Discord's word: Lounge, a voice channel, lists after #memes and
    // #news, by position, though it came first.
    change_marks(&mut app, |_, marks| {
        let mut settings =
            icebreak_discord_proto::notifications::Notifications::clone(&marks.notifications);
        for (channel, flags) in [("14", 6144), ("13", 6144), ("12", 2048 | 1024)] {
            let known = settings.overrides.entry(channel.into()).or_default();
            *known = Override { flags, ..*known };
        }
        marks.notifications = Arc::new(settings);
    });
    assert_eq!(
        app.state.servers[0].pinned,
        ["discord:10:12", "discord:10:13", "discord:10:14"]
    );
    assert!(app.menu_choices("discord:10:13").contains(&UnpinChannel));
    assert_eq!(pin(&mut app, "discord:10:13", false), 4096);
    assert_eq!(
        pin(&mut app, "discord:10:12", false),
        1024,
        "its other flags stay"
    );
    assert!(
        app.dispatch(Action::Place(PlaceAction::PinChannel {
            room: "discord:10:13".into(),
            pinned: true,
        }))
        .is_empty(),
        "already pinned"
    );
}

#[test]
fn a_community_server_lists_only_the_channels_followed_as_discords_client_does() {
    use MenuChoice::*;
    use icebreak_discord_proto::notifications::Override;
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    let listed = |app: &Application| {
        app.state
            .scoped_rooms()
            .map(|room| room.name.clone())
            .collect::<Vec<_>>()
    };
    let settings = |app: &mut Application, server_flags: u64, flags: &[(&str, u64)]| {
        let flags: Vec<(String, u64)> = flags
            .iter()
            .map(|(channel, flags)| ((*channel).to_owned(), *flags))
            .collect();
        change_server(app, |server| server.community = true);
        change_marks(app, move |_, marks| {
            let mut settings =
                icebreak_discord_proto::notifications::Notifications::clone(&marks.notifications);
            // Muted channels show, to see only what following hides.
            settings.hide_muted_channels = false;
            settings.flags = server_flags;
            for (channel, flags) in flags {
                let known = settings.overrides.entry(channel).or_default();
                *known = Override { flags, ..*known };
            }
            marks.notifications = Arc::new(settings);
        });
    };
    let follow = |app: &mut Application, room: &str, follow| match app
        .dispatch(Action::Place(PlaceAction::FollowChannel {
            room: room.into(),
            follow,
        }))
        .as_slice()
    {
        [Effect::Backend(Command::Room(RoomCommand::FollowChannel { room: sent, flags }))]
            if sent == room =>
        {
            Some(*flags)
        }
        [] => None,
        other => panic!("{} effects", other.len()),
    };

    // Outside a Community server, nothing to choose.
    assert_eq!(
        app.server_notifications("discord:10").unwrap().show_all,
        None
    );
    assert!(!app.menu_choices("discord:10").contains(&ShowAllChannels));

    // A Community server shows every channel until told otherwise.
    settings(&mut app, 0, &[]);
    assert_eq!(listed(&app), ["general", "news", "memes", "Lounge"]);
    assert_eq!(
        app.server_notifications("discord:10").unwrap().show_all,
        Some(true)
    );
    let choices = app.menu_choices("discord:10");
    let at = choices.iter().position(|choice| *choice == ShowAllChannels);
    assert_eq!(at.map(|at| choices[at + 1]), Some(HideMuted));
    assert!(app.header_choices("discord:10").contains(&ShowAllChannels));
    assert_eq!(
        follow(&mut app, "discord:10:11", true),
        None,
        "not while all show"
    );
    // Turning it off with none followed follows every channel she sees.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::ShowAllChannels { server: "discord:10".into(), show: false })).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ShowAllChannels { server, flags: 16384, follow }))]
            if server == "discord:10"
                && *follow == [("11".into(), 4096), ("12".into(), 4096), ("13".into(), 4096), ("14".into(), 4096)]
    ));

    // Following #general alone hides #news and Lounge. #memes stays
    // because it mentions her; Lounge, a voice channel, lists after the
    // categories, as Discord's client lists those not followed.
    settings(&mut app, 16384 | 1, &[("11", 4096)]);
    assert_eq!(
        app.server_notifications("discord:10").unwrap().show_all,
        Some(false)
    );
    assert_eq!(listed(&app), ["general", "memes"]);
    let unfollowed = |app: &Application| -> Vec<String> {
        app.state
            .unfollowed_voice(&app.state.navigation)
            .map(|room| room.name.clone())
            .collect()
    };
    assert_eq!(unfollowed(&app), ["Lounge"]);
    app.dispatch(Action::SelectRoom("discord:10:12".into()));
    assert_eq!(
        listed(&app),
        ["general", "news", "memes"],
        "the open one stays"
    );
    assert_eq!(
        app.menu_choices("discord:10:11"),
        [
            AddFavorite,
            PinChannel,
            RemoveFromChannelList,
            CopyLink,
            ChannelMute,
            ChannelNotifications,
            EditChannel,
            CopyId
        ],
        "after pinning, before the link"
    );
    assert!(
        app.menu_choices("discord:10:12")
            .contains(&AddToChannelList)
    );
    assert_eq!(
        app.menu_choices("discord:10:4").first(),
        Some(&MarkRead),
        "#memes is unread"
    );
    assert_eq!(app.menu_choices("discord:10:4")[1], AddToChannelList);
    assert_eq!(follow(&mut app, "discord:10:12", true), Some(4096));
    assert_eq!(follow(&mut app, "discord:10:11", false), Some(0));
    assert_eq!(follow(&mut app, "discord:10:11", true), None, "followed");
    // Turning it back on keeps what she follows; off again follows nothing more.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::ShowAllChannels { server: "discord:10".into(), show: true })).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ShowAllChannels { flags: 1, follow, .. }))]
            if follow.is_empty()
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::ShowAllChannels {
            server: "discord:10".into(),
            show: false
        }))
        .is_empty(),
        "already off"
    );

    // Following the category follows each channel in it; a channel's menu
    // then unfollows the category, and a pinned channel shows unfollowed.
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    settings(&mut app, 16384, &[("11", 0), ("4", 4096)]);
    assert_eq!(listed(&app), ["general", "news", "memes", "Lounge"]);
    assert!(
        app.menu_choices("discord:10:12")
            .contains(&UnfollowCategory)
    );
    assert!(
        app.menu_choices("discord:10:4")
            .contains(&RemoveFromChannelList)
    );
    assert_eq!(follow(&mut app, "discord:10:4", false), Some(0));
    settings(&mut app, 16384, &[("4", 0), ("12", 2048)]);
    assert_eq!(listed(&app), ["general", "news", "memes"]);
    app.dispatch(Action::SelectRoom("discord:10:13".into()));
    assert_eq!(listed(&app), ["news", "memes"]);
    assert_eq!(
        follow(&mut app, "discord:10:12", true),
        Some(2048 | 4096),
        "keeps the pin"
    );
}

#[test]
fn browse_channels_ticks_the_channels_followed_as_discords_client_does() {
    use icebreak_discord_proto::notifications::Override;
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    let settings = |app: &mut Application, server_flags: u64, flags: &[(&str, u64)]| {
        let flags: Vec<(String, u64)> = flags
            .iter()
            .map(|(channel, flags)| ((*channel).to_owned(), *flags))
            .collect();
        change_server(app, |server| server.community = true);
        change_marks(app, move |_, marks| {
            let mut settings =
                icebreak_discord_proto::notifications::Notifications::clone(&marks.notifications);
            settings.flags = server_flags;
            for (channel, flags) in flags {
                let known = settings.overrides.entry(channel).or_default();
                *known = Override { flags, ..*known };
            }
            marks.notifications = Arc::new(settings);
        });
    };
    fn ticked(app: &Application) -> Vec<(&str, bool, bool)> {
        app.state
            .browse
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|row| (row.name.as_str(), row.followed, row.by_category))
            .collect()
    }
    let tick = |app: &mut Application, room: &str, follow| {
        app.dispatch(Action::Overlay(OverlayAction::BrowseFollow {
            room: room.into(),
            follow,
        }))
    };
    app.dispatch(Action::Overlay(OverlayAction::BrowseChannels));
    assert!(app.state.browse.is_none(), "not a Community server");

    // With Show All Channels on and none followed, every box is ticked.
    settings(&mut app, 0, &[]);
    app.dispatch(Action::Overlay(OverlayAction::BrowseChannels));
    assert_eq!(app.state.selected, None, "in place of the conversation");
    let browse = app.state.browse.as_ref().unwrap();
    assert_eq!(browse.server, "discord:10");
    let kinds: Vec<_> = browse
        .rows
        .iter()
        .map(|row| (row.id.as_str(), row.kind))
        .collect();
    assert_eq!(
        kinds,
        [
            ("discord:10:4", BrowsedKind::Category),
            ("discord:10:11", BrowsedKind::Text),
            ("discord:10:12", BrowsedKind::Text),
            ("discord:10:13", BrowsedKind::Text),
            ("discord:10:14", BrowsedKind::Voice),
        ]
    );
    assert!(ticked(&app).iter().all(|(_, followed, _)| *followed));
    assert!(matches!(
        tick(&mut app, "discord:10:4", false).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ShowAllChannels { flags: 16384, follow, .. }))]
            if follow.is_empty()
    ));
    // Clearing one follows the rest and lists only those.
    assert!(matches!(
        tick(&mut app, "discord:10:12", false).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ShowAllChannels { server, flags: 16384, follow }))]
            if server == "discord:10"
                && *follow == [("11".into(), 4096), ("13".into(), 4096), ("14".into(), 4096)]
    ));
    assert!(
        tick(&mut app, "discord:10:11", true).is_empty(),
        "already ticked"
    );

    // Discord's word shows; ticking a channel or the category follows it.
    settings(&mut app, 16384, &[("11", 4096), ("13", 4096), ("14", 4096)]);
    assert!(matches!(
        tick(&mut app, "discord:10:14", false).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::FollowChannel { room, flags: 0 }))]
            if room == "discord:10:14"
    ));
    settings(&mut app, 16384, &[("14", 0)]);
    assert!(!app.state.scoped_rooms().any(|room| room.voice));
    settings(&mut app, 16384, &[("14", 4096)]);
    assert_eq!(
        ticked(&app),
        [
            ("Talk", false, false),
            ("general", true, false),
            ("news", false, false),
            ("memes", true, false),
            ("Lounge", true, false),
        ]
    );
    assert!(matches!(
        tick(&mut app, "discord:10:4", true).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::FollowChannel { room, flags: 4096 }))]
            if room == "discord:10:4"
    ));
    // A followed category's channels change only with it.
    settings(&mut app, 16384, &[("4", 4096)]);
    assert_eq!(ticked(&app)[2], ("news", true, true));
    assert!(tick(&mut app, "discord:10:12", false).is_empty());

    // With Show All Channels on and some followed, ticking one turns it off.
    settings(&mut app, 0, &[("4", 0), ("11", 4096), ("13", 0), ("14", 0)]);
    assert!(matches!(
        tick(&mut app, "discord:10:12", true).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ShowAllChannels { flags: 16384, follow, .. }))]
            if *follow == [("12".into(), 4096)]
    ));

    // A conversation, or another place, takes its place.
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    assert!(app.state.browse.is_none());
    app.dispatch(Action::Overlay(OverlayAction::BrowseChannels));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    assert!(app.state.browse.is_none());
}
