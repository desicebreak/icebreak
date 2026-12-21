use super::*;
use icebreak_app_admin::emoji_name;

#[test]
fn expression_pages_follow_the_servers_pages_for_expression_managers() {
    let app = discord_server();
    assert!(
        !app.settings_sections(SERVER)
            .contains(&SettingsSection::Emoji)
    );
    let app = discord_server_granting(permission::CREATE_GUILD_EXPRESSIONS);
    assert_eq!(
        app.settings_sections(SERVER),
        [
            SettingsSection::Emoji,
            SettingsSection::Stickers,
            SettingsSection::Soundboard,
        ]
    );
    let app =
        discord_server_granting(permission::MANAGE_GUILD | permission::MANAGE_GUILD_EXPRESSIONS);
    let sections = app.settings_sections(SERVER);
    let at = |section| sections.iter().position(|&known| known == section).unwrap();
    assert!(at(SettingsSection::BoostPerks) < at(SettingsSection::Emoji));
    assert!(at(SettingsSection::Stickers) < at(SettingsSection::Members));
    let mut app = app;
    open(
        &mut app,
        SettingsSection::Stickers,
        ServerSettingsPage::Stickers {
            stickers: vec![],
            settings: settings(0, &[]),
        },
    );
    assert!(app.state.server_settings.as_ref().unwrap().immediate());
}

#[test]
fn emoji_slots_and_names_are_counted_as_discords_client_counts_them() {
    let page = |tier, features: &[&str], extra| {
        let mut settings = settings(tier, features);
        settings.extra_emoji_slots = extra;
        EmojiPage::new(vec![emoji("1", true, "1")], settings).slots()
    };
    assert_eq!(page(0, &[], Some(0)), 50);
    assert_eq!(page(2, &[], Some(100)), 150);
    assert_eq!(page(0, &["MORE_EMOJI"], Some(0)), 200);
    assert_eq!(page(3, &["MORE_EMOJI"], Some(200)), 250);
    // No premium_features: by level.
    assert_eq!(page(1, &[], None), 100);
    assert_eq!(page(3, &[], None), 250);
    let page = EmojiPage::new(vec![emoji("1", true, "1")], settings(0, &[]));
    assert_eq!((page.free(true), page.free(false)), (49, 50));

    assert_eq!(emoji_name("party parrot!"), "partyparrot");
    assert_eq!(emoji_name("é"), "__");
    assert_eq!(emoji_name(&"a".repeat(40)).len(), 32);
}

#[test]
fn an_emoji_is_uploaded_from_a_file_and_named_after_it() {
    let mut app = discord_server_granting(permission::CREATE_GUILD_EXPRESSIONS);
    open(
        &mut app,
        SettingsSection::Emoji,
        ServerSettingsPage::Emoji {
            emojis: vec![emoji("1", false, "2")],
            settings: settings(0, &[]),
        },
    );
    let effects = app.dispatch(Action::Settings(SettingsAction::PickServerPicture {
        kind: ServerPicture::Emoji,
        path: "/tmp/party parrot!.gif".into(),
    }));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Server(
            ServerCommand::ServerPicture { .. }
        ))]
    ));
    app.apply(Event::Server(ServerEvent::ServerPicture {
        kind: ServerPicture::Emoji,
        path: "/tmp/party parrot!.gif".into(),
        result: Ok(picked("image/gif")),
    }));
    let upload = emojis(&app).upload.as_ref().unwrap();
    assert_eq!(upload.name, "partyparrot");
    assert!(upload.animated());

    // Spaces become `_` as they're typed; the rest goes on Finish.
    app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Name(
        "party parrot!".into(),
    ))));
    assert_eq!(emojis(&app).upload.as_ref().unwrap().name, "party_parrot!");
    let Some(EmojiAction::Upload { name, picture }) =
        emoji_asked(app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Finish))))
    else {
        panic!("no upload");
    };
    assert_eq!((name.as_str(), picture.mime), ("party_parrot", "image/gif"));
    assert!(emojis(&app).upload.as_ref().unwrap().saving);
    assert!(
        emoji_asked(app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Finish))))
            .is_none()
    );

    // Refused: the dialog stays, saying why.
    app.apply(Event::Server(ServerEvent::EmojisChanged {
        server: SERVER.into(),
        upload: true,
        result: Err("This server does not have any open emoji slots!".into()),
        emojis: Some(vec![emoji("1", false, "2")]),
    }));
    let upload = emojis(&app).upload.as_ref().unwrap();
    assert!(!upload.saving && upload.error.as_deref().unwrap().contains("slots"));

    emoji_asked(app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Finish)))).unwrap();
    emojis_now(
        &mut app,
        true,
        vec![emoji("1", false, "2"), emoji("3", true, "1")],
    );
    let page = emojis(&app);
    assert!(page.upload.is_none());
    assert_eq!(page.count(true), 1);
}

#[test]
fn emoji_without_slots_isnt_sent() {
    let mut app = discord_server_granting(permission::MANAGE_GUILD_EXPRESSIONS);
    let full = (0..50).map(|n| emoji(&n.to_string(), false, "2")).collect();
    open(
        &mut app,
        SettingsSection::Emoji,
        ServerSettingsPage::Emoji {
            emojis: full,
            settings: settings(0, &[]),
        },
    );
    app.dispatch(Action::Settings(SettingsAction::PickServerPicture {
        kind: ServerPicture::Emoji,
        path: "smile.png".into(),
    }));
    app.apply(Event::Server(ServerEvent::ServerPicture {
        kind: ServerPicture::Emoji,
        path: "smile.png".into(),
        result: Ok(picked("image/png")),
    }));
    assert!(
        emoji_asked(app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Finish))))
            .is_none()
    );
    let upload = emojis(&app).upload.as_ref().unwrap();
    assert_eq!(
        upload.error.as_deref(),
        Some("This server does not have any open emoji slots!")
    );
    app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Cancel)));
    assert!(emojis(&app).upload.is_none());
}

#[test]
fn emoji_change_at_once_and_create_only_changes_its_own() {
    // Alice is "1": Create Expressions changes only what she uploaded.
    let mut app = discord_server_granting(permission::CREATE_GUILD_EXPRESSIONS);
    open(
        &mut app,
        SettingsSection::Emoji,
        ServerSettingsPage::Emoji {
            emojis: vec![
                emoji("5", false, "2"),
                emoji("6", false, "1"),
                emoji("7", false, "1"),
            ],
            settings: settings(0, &[]),
        },
    );
    let rename = |id: &str, name: &str| {
        Action::Settings(SettingsAction::Emoji(EmojiInput::Rename {
            id: id.into(),
            name: name.into(),
        }))
    };
    assert!(emoji_asked(app.dispatch(rename("5", "theirs"))).is_none());
    assert!(
        emoji_asked(
            app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Delete(
                "5".into()
            ))))
        )
        .is_none()
    );
    assert!(matches!(
        emoji_asked(app.dispatch(rename("6", "my emoji"))),
        Some(EmojiAction::Rename { id, name }) if id == "6" && name == "myemoji"
    ));
    assert_eq!(emojis(&app).emojis[1].name, "myemoji");
    assert!(matches!(
        emoji_asked(app.dispatch(Action::Settings(SettingsAction::Emoji(EmojiInput::Delete("7".into()))))),
        Some(EmojiAction::Delete(id)) if id == "7"
    ));
    assert_eq!(emojis(&app).emojis.len(), 2);

    // The first answer's list predates the delete: only the last is taken.
    emojis_now(
        &mut app,
        false,
        vec![
            emoji("5", false, "2"),
            ServerEmoji {
                name: "myemoji".into(),
                ..emoji("6", false, "1")
            },
            emoji("7", false, "1"),
        ],
    );
    assert_eq!(emojis(&app).emojis.len(), 2);
    app.apply(Event::Server(ServerEvent::EmojisChanged {
        server: SERVER.into(),
        upload: false,
        result: Err("Oh no! Something went wrong.".into()),
        emojis: Some(vec![emoji("5", false, "2"), emoji("7", false, "1")]),
    }));
    let ids: Vec<_> = emojis(&app).emojis.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["5", "7"]);
    assert!(app.state.server_settings.as_ref().unwrap().error.is_some());
}

#[test]
fn emoji_changed_elsewhere_are_fetched_again() {
    let mut app = discord_server_granting(permission::MANAGE_GUILD_EXPRESSIONS);
    open(
        &mut app,
        SettingsSection::Emoji,
        ServerSettingsPage::Emoji {
            emojis: vec![],
            settings: settings(0, &[]),
        },
    );
    // A snapshot with the same emoji asks for nothing.
    change_server(&mut app, |_| {});
    assert!(emojis(&app).emojis.is_empty());
    // GUILD_EMOJIS_UPDATE's new list does.
    let snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    let mut server = icebreak_discord_proto::ready::Server::clone(&snapshot.servers[0]);
    server.emojis = Arc::new(icebreak_discord_proto::ready::emojis(
        &serde_json::json!([{"id": "8", "name": "new"}]),
    ));
    let mut snapshot = snapshot;
    snapshot.servers[0].server = Arc::new(server);
    let effects = app.apply(discord_event(snapshot));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Server(ServerCommand::Emoji {
            action: EmojiAction::Reload,
            ..
        }))
    )));
}

#[test]
fn sticker_cards_fill_by_boost_level() {
    let page = |count, tier, features: &[&str]| {
        let list = (0..count)
            .map(|n: usize| sticker(&n.to_string(), "1"))
            .collect();
        StickersPage::new(list, settings(tier, features))
    };
    let shape = |page: &StickersPage| {
        page.cards()
            .iter()
            .map(|card| (card.stickers.len(), card.slots, card.unlocked, card.next))
            .collect::<Vec<_>>()
    };
    let free = page(3, 0, &[]);
    assert_eq!(
        shape(&free),
        [
            (3, 5, true, true),
            (0, 10, false, false),
            (0, 15, false, false),
            (0, 30, false, false)
        ]
    );
    assert!(!free.full());
    let one = page(7, 1, &[]);
    assert_eq!(shape(&one)[..2], [(5, 5, true, false), (2, 10, true, true)]);
    assert!(page(5, 0, &[]).full());
    let more = page(0, 0, &["MORE_STICKERS"]);
    assert_eq!((more.level(), more.slots()), (3, 120));
    assert_eq!(shape(&more)[3], (0, 90, true, false));
}
