use super::*;
use icebreak_model::chat::{DiscoverableServer, DiscoveryPage, Picture, Pixels};
use icebreak_protocol::chat::{DiscordAccount, PickedPicture};

#[test]
fn discord_links_icebreak_cant_show_are_left_to_the_browser() {
    use discord::DiscordRoute;
    let channel = |guild: &str, channel: &str| DiscordRoute::Channel {
        guild: guild.into(),
        channel: channel.into(),
    };
    let user = DiscordRoute::User {
        user: "4242".into(),
    };
    let event = |guild: &str| DiscordRoute::Event {
        guild: guild.into(),
        event: "12".into(),
    };
    let mut app = discord_server();
    let state = &app.state;
    assert!(state.opens_discord_route(&DiscordRoute::Server { guild: "10".into() }));
    assert!(state.opens_discord_route(&channel("10", "11")));
    assert!(
        state.opens_discord_route(&channel("10", "77")),
        "a thread, which opening asks for"
    );
    assert!(state.opens_discord_route(&user));
    assert!(state.opens_discord_route(&event("10")));
    assert!(
        !state.opens_discord_route(&DiscordRoute::Server { guild: "50".into() }),
        "a server the account isn't in"
    );
    assert!(!state.opens_discord_route(&event("50")));
    assert!(!state.opens_discord_route(&channel("50", "51")));
    assert!(
        !state.opens_discord_route(&channel("@me", "77")),
        "an unknown DM"
    );

    app.state.discord_mut().online = false;
    let state = &app.state;
    assert!(state.opens_discord_route(&channel("10", "11")), "listed");
    assert!(!state.opens_discord_route(&channel("10", "77")));
    assert!(!state.opens_discord_route(&user));
    assert!(!state.opens_discord_route(&DiscordRoute::Invite { code: "abc".into() }));
    assert!(
        !state.opens_discord_route(&event("10")),
        "the server is listed, but the event can't be looked up"
    );
}

#[test]
fn join_a_server_shows_the_invite_and_joins_on_the_click() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::OpenJoinServer));
    assert!(
        app.dispatch(Action::Place(PlaceAction::FindInvite("two words".into())))
            .is_empty()
    );
    assert!(app.state.join.as_ref().unwrap().error.is_some());

    let effects = app.dispatch(Action::Place(PlaceAction::FindInvite(
        " https://discord.gg/abc ".into(),
    )));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ResolveInvite { code, typed: Some(typed) }))]
            if code == "abc" && typed == " https://discord.gg/abc "
    ));
    let join = app.state.join.clone().unwrap();
    assert!(join.resolving && join.error.is_none());
    // An answer about another invite, typed before, changes nothing.
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "old".into(),
        result: Ok(invite_to("old", "30", "31")),
    }));
    assert!(app.state.join.as_ref().unwrap().preview.is_none());
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "abc".into(),
        result: Ok(invite_to("abc", "20", "21")),
    }));
    let join = app.state.join.clone().unwrap();
    assert!(!join.resolving && !join.member);
    assert_eq!(join.preview.unwrap().name, "Builders");

    let effects = app.dispatch(Action::Place(PlaceAction::JoinServer));
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenPage(page)] if page == "https://discord.gg/abc"
    ));
    assert!(app.state.join.is_none());

    // Once Discord lists the server, the pending open takes effect.
    let mut snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    let joined = icebreak_discord_proto::ready::server(&serde_json::json!({
        "id": "20", "owner_id": "99",
        "properties": {"name": "Builders"},
        "roles": [{"id": "20", "name": "@everyone", "position": 0,
                   "permissions": icebreak_discord_proto::ready::permission::VIEW_CHANNEL.to_string()}],
        "channels": [{"id": "21", "type": 0, "name": "general", "position": 0}],
    }))
    .unwrap();
    snapshot.servers.push(MarkedServer::from(joined));
    app.apply(discord_event(snapshot));
    assert_eq!(app.state.selected.as_deref(), Some("discord:20:21"));
    assert_eq!(
        app.state.navigation,
        Navigation::Server("discord:20".into())
    );
}

#[test]
fn an_invite_link_opens_the_server_or_the_dialog() {
    let mut app = discord_server();
    // A link to a server she's in goes straight there.
    let effects = app.dispatch(Action::Place(PlaceAction::OpenInviteLink("in".into())));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::ResolveInvite { typed: None, .. }
        ))]
    ));
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "in".into(),
        result: Ok(invite_to("in", "10", "13")),
    }));
    assert!(app.state.join.is_none());
    assert_eq!(app.state.selected.as_deref(), Some("discord:10:13"));

    // One she isn't in shows it, and Join opens the browser to accept it.
    app.dispatch(Action::Place(PlaceAction::OpenInviteLink("new".into())));
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "new".into(),
        result: Ok(invite_to("new", "30", "31")),
    }));
    let effects = app.dispatch(Action::Place(PlaceAction::JoinServer));
    assert!(matches!(
        effects.as_slice(),
        [Effect::OpenPage(page)] if page == "https://discord.gg/new"
    ));
    assert!(app.state.join.is_none());
}

#[test]
fn an_unknown_invite_says_so() {
    let mut app = discord_server();
    app.dispatch(Action::Place(PlaceAction::OpenJoinServer));
    app.dispatch(Action::Place(PlaceAction::FindInvite("gone".into())));
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "gone".into(),
        result: Err("This invite is invalid or has expired.".into()),
    }));
    let join = app.state.join.clone().unwrap();
    assert!(join.preview.is_none() && !join.resolving);
    assert_eq!(
        join.error.as_deref(),
        Some("This invite is invalid or has expired.")
    );
}

#[test]
fn server_discovery_loads_filters_paginates_and_opens_servers() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    assert_eq!(
        app.state.navigation,
        Navigation::Server("discord:10".into())
    );
    let effects = app.dispatch(Action::Overlay(OverlayAction::OpenDiscover));
    assert_eq!(app.state.navigation, Navigation::DirectMessages);
    assert_eq!(app.state.dm_screen, Some(DmScreen::Discover));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Server(ServerCommand::DiscoverServers {
            category: None,
            query,
            offset: 0,
        })) if query.is_empty()
    )));

    app.apply(Event::Server(ServerEvent::DiscoverLoaded {
        category: None,
        query: String::new(),
        offset: 0,
        result: Ok(DiscoveryPage {
            total: 2,
            guilds: vec![DiscoverableServer {
                id: "500".into(),
                name: "Rust Hub".into(),
                description: "Systems chat".into(),
                vanity_url: Some("rusthub".into()),
                members: 1200,
                online: 300,
                verified: true,
                ..Default::default()
            }],
        }),
    }));
    let discover = app.state.discover.as_ref().unwrap();
    assert!(!discover.loading);
    assert_eq!(discover.guilds.len(), 1);
    assert_eq!(discover.total, 2);

    // Typed but not searched, the field leaves Load more on the shown
    // results' query.
    app.dispatch(Action::Overlay(OverlayAction::DiscoverQuery(
        "chess".into(),
    )));
    assert!(matches!(
        app.dispatch(Action::Overlay(OverlayAction::DiscoverMore)).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::DiscoverServers {
            category: None,
            query,
            offset: 1,
        }))] if query.is_empty()
    ));
    app.apply(Event::Server(ServerEvent::DiscoverLoaded {
        category: None,
        query: String::new(),
        offset: 1,
        result: Ok(DiscoveryPage {
            total: 2,
            guilds: vec![DiscoverableServer {
                id: "501".into(),
                name: "Go Hub".into(),
                ..Default::default()
            }],
        }),
    }));
    let discover = app.state.discover.as_ref().unwrap();
    assert!(!discover.loading);
    assert_eq!(discover.guilds.len(), 2);
    // Submitted, it searches from the top.
    assert!(matches!(
        app.dispatch(Action::Overlay(OverlayAction::DiscoverSearch)).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::DiscoverServers {
            query,
            offset: 0,
            ..
        }))] if query == "chess"
    ));
    app.apply(Event::Server(ServerEvent::DiscoverLoaded {
        category: None,
        query: "chess".into(),
        offset: 0,
        result: Ok(DiscoveryPage {
            total: 1,
            guilds: vec![DiscoverableServer {
                id: "500".into(),
                name: "Rust Hub".into(),
                vanity_url: Some("rusthub".into()),
                ..Default::default()
            }],
        }),
    }));

    // Clicking Join opens the vanity invite in browser.
    assert!(matches!(
        app.dispatch(Action::Overlay(OverlayAction::OpenDiscoveredServer("500".into()))).as_slice(),
        [Effect::OpenPage(url)] if url == "https://discord.gg/rusthub"
    ));

    // Switching category dispatches a filtered fetch.
    assert!(matches!(
        app.dispatch(Action::Overlay(OverlayAction::DiscoverCategory(1)))
            .as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::DiscoverServers {
                category: Some(1),
                offset: 0,
                ..
            }
        ))]
    ));
}

#[test]
fn creating_a_server_validates_name_reads_icon_and_dispatches_create() {
    let mut app = discord_server();
    // An empty name without one, as Discord's client suggests.
    app.dispatch(Action::Place(PlaceAction::OpenCreateServer));
    assert_eq!(app.state.create_server.as_ref().unwrap().name, "");
    // The Discord account's name, not the one Matrix may show.
    app.state.discord_mut().name = Some("Matrix Alice".into());
    app.state.discord_mut().active = "1".into();
    app.state.discord_mut().saved = vec![DiscordAccount {
        id: "1".into(),
        username: "alice".into(),
        name: "Alice".into(),
        avatar: None,
    }];
    app.dispatch(Action::Place(PlaceAction::OpenCreateServer));
    let dialog = app.state.create_server.as_ref().unwrap();
    assert_eq!(dialog.name, "Alice's server");
    assert!(app.state.join.is_none());

    // Name shorter than 2 chars shows an inline error.
    app.dispatch(Action::Place(PlaceAction::CreateServerName("a".into())));
    assert!(
        app.dispatch(Action::Place(PlaceAction::CreateServer))
            .is_empty()
    );
    assert!(app.state.create_server.as_ref().unwrap().error.is_some());

    // Picking an icon reads it off-thread; CreateServer dispatches once ready.
    app.dispatch(Action::Place(PlaceAction::CreateServerName(
        "My New Guild".into(),
    )));
    let icon_path = std::path::PathBuf::from("icon.png");
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::CreateServerIcon(Some(icon_path.clone())))).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ReadServerCreateIcon(p)))]
            if *p == icon_path
    ));
    assert!(app.state.create_server.as_ref().unwrap().reading_icon);
    let picked = PickedPicture {
        mime: "image/png",
        data: vec![1, 2, 3].into(),
        preview: Arc::new(Picture {
            width: 1,
            height: 1,
            rgba: Pixels::new(1, 1, vec![0; 4]),
            animation: None,
        }),
    };
    app.apply(Event::Server(ServerEvent::ServerCreateIconRead(Ok(picked))));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::CreateServer)).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::CreateServer { name, icon: Some(_) }))]
            if name == "My New Guild"
    ));
    assert!(app.state.create_server.as_ref().unwrap().creating);
    app.apply(Event::Server(ServerEvent::ServerCreated(Ok("999".into()))));
    assert!(app.state.create_server.is_none());

    // The new server opens once Discord's GUILD_CREATE lists it.
    assert_ne!(
        app.state.navigation,
        Navigation::Server("discord:999".into())
    );
    let mut snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    let made = icebreak_discord_proto::ready::server(&serde_json::json!({
        "id": "999", "owner_id": "1",
        "properties": {"name": "My New Guild"},
        "roles": [{"id": "999", "name": "@everyone", "position": 0,
                   "permissions": icebreak_discord_proto::ready::permission::VIEW_CHANNEL.to_string()}],
        "channels": [{"id": "1000", "type": 0, "name": "general", "position": 0}],
    }))
    .unwrap();
    snapshot.servers.push(MarkedServer::from(made));
    app.apply(discord_event(snapshot));
    assert_eq!(
        app.state.navigation,
        Navigation::Server("discord:999".into())
    );
}

#[test]
fn inline_invite_cards_extract_deduplicate_cache_and_join() {
    assert_eq!(
        discord::invite_codes(
            "Join https://discord.gg/abc123 and `https://discord.gg/code` or <https://discord.gg/suppressed> and https://discord.com/invite/xyz789 plus https://discord.gg/abc123!"
        ),
        vec![
            "abc123".to_owned(),
            "suppressed".to_owned(),
            "xyz789".to_owned()
        ]
    );

    let mut app = discord_server();
    // First resolution dispatches ResolveInvite; second is deduplicated.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::ResolveInlineInvite("abc123".into()))).as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::ResolveInvite { code, typed: None }))]
            if code == "abc123"
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::ResolveInlineInvite(
            "abc123".into()
        )))
        .is_empty()
    );
    assert_eq!(
        app.state.inline_invites.get("abc123"),
        Some(&InlineInvite::Loading)
    );

    // Resolving caches the preview without opening JoinDialog.
    let preview = invite_to("abc123", "99", "999");
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "abc123".into(),
        result: Ok(preview.clone()),
    }));
    assert!(app.state.join.is_none());
    assert_eq!(
        app.state.inline_invites.get("abc123"),
        Some(&InlineInvite::Valid(preview))
    );

    // Accepting a non-member invite opens the browser invite page.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::AcceptInlineInvite("abc123".into()))).as_slice(),
        [Effect::OpenPage(url)] if url == "https://discord.gg/abc123"
    ));

    // Invalid invite caches as Invalid.
    app.dispatch(Action::Place(PlaceAction::ResolveInlineInvite(
        "dead".into(),
    )));
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "dead".into(),
        result: Err("expired".into()),
    }));
    assert_eq!(
        app.state.inline_invites.get("dead"),
        Some(&InlineInvite::Invalid)
    );

    // A friend's invite gets no card, rather than an Invalid Invite one.
    app.dispatch(Action::Place(PlaceAction::ResolveInlineInvite(
        "friend".into(),
    )));
    app.apply(Event::Server(ServerEvent::InviteResolved {
        code: "friend".into(),
        result: Err(icebreak_discord_proto::invite::NOT_A_SERVER.into()),
    }));
    assert_eq!(
        app.state.inline_invites.get("friend"),
        Some(&InlineInvite::NotAServer)
    );
}

#[test]
fn invite_links_are_found_as_discords_client_finds_them() {
    let codes = |body: &str| discord::invite_codes(body);
    // Without https:// at a word's start, but not glued to other text.
    assert_eq!(codes("discord.gg/bare"), ["bare"]);
    assert_eq!(codes("see discord.com/invite/web."), ["web"]);
    assert!(codes("xdiscord.gg/glued").is_empty());
    // Ended by brackets and quotes, trailing punctuation left off.
    assert_eq!(codes("[here](https://discord.gg/masked)"), ["masked"]);
    assert_eq!(
        codes("(https://discord.gg/paren), \"https://discord.gg/q\"?"),
        ["paren", "q"]
    );
    // Code blocks and spans, but not a lone backtick.
    assert!(codes("```\nhttps://discord.gg/fenced\n```").is_empty());
    assert!(codes("``https://discord.gg/double``").is_empty());
    assert!(codes("```https://discord.gg/unclosed").is_empty());
    assert_eq!(codes("it` https://discord.gg/after"), ["after"]);
    // Ten at most.
    let many: Vec<String> = (0..12)
        .map(|n| format!("https://discord.gg/c{n}"))
        .collect();
    assert_eq!(codes(&many.join(" ")).len(), 10);
    assert!(codes("https://example.com/invite/nope").is_empty());
}
