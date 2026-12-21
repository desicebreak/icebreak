use super::*;

#[test]
#[cfg(feature = "discord")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
fn the_sticker_picker_lists_the_servers_own_stickers_from_discord() {
    use crate::backend::Backend;
    use icebreak_protocol::{backend::Which, runtime::BackgroundRuntime};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    assert!(
        icebreak_discord_proto::client::test_server().is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    // The fake's server and #general.
    let (guild, general) = ("1400000000000000100", "1400000000000000102");
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let root = tempfile::tempdir().unwrap();
    let (backend, mut events) = Backend::start(
        runtime,
        root.path().into(),
        crate::application::discord_networks(),
        Which::Saved,
    );
    let mut app = new_application();
    // What the window does with every event and effect.
    let send = |backend: &Backend, effects: Vec<Effect>| {
        for effect in effects {
            if let Effect::Backend(command) = effect {
                let _ = backend.send(command);
            }
        }
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    while !app.state.discord().online {
        let Ok(event) = events.try_recv() else {
            assert!(
                Instant::now() < deadline,
                "the fake Discord never came online"
            );
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        let effects = app.apply(event);
        send(&backend, effects);
    }
    // Open the fake's channel, then the sticker picker as the button does.
    for action in [
        Action::Overlay(OverlayAction::Navigate(Navigation::Server(
            discord::server_id(guild),
        ))),
        Action::SelectRoom(discord::room_id(guild, general)),
    ] {
        let effects = app.dispatch(action);
        send(&backend, effects);
    }
    // READY gave the server's stickers, which list as the picker opens.
    let opened = app.dispatch(Action::Picker(PickerAction::OpenStickers));
    send(&backend, opened);
    // Discord's answer, applied as the window applies it.
    let server_stickers = |app: &Application| {
        app.state
            .stickers
            .servers
            .iter()
            .find(|server| server.id == guild)
            .is_none_or(|server| server.stickers.is_empty())
    };
    while server_stickers(&app) {
        let Ok(event) = events.try_recv() else {
            assert!(
                Instant::now() < deadline,
                "no server stickers: collections {:?}, error {:?}",
                app.state
                    .stickers
                    .collections(true)
                    .iter()
                    .map(|collection| collection.name.clone())
                    .collect::<Vec<_>>(),
                app.state.stickers.error
            );
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        let effects = app.apply(event);
        send(&backend, effects);
    }
    let collections = app.state.stickers.listed(false);
    let server = collections
        .iter()
        .find(|collection| collection.id == guild)
        .expect("the picker lists the open server's own stickers");
    assert_eq!(server.name, "Server");
    assert!(
        server
            .stickers
            .iter()
            .any(|(sticker, usable)| sticker.name == "Wave" && *usable),
        "the open server's Wave sticker is usable without Nitro"
    );
}

#[test]
fn discord_emoji_favourites_and_uses_rank_and_last_through_partial_updates() {
    let mut app = connected();
    let now = icebreak_text::clock::now_ms();
    let used = |total, days: &[u64]| icebreak_model::chat::PlaceUses {
        total,
        recent: days.iter().map(|days| now - days * 86_400_000).collect(),
    };
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            favorites: Some(vec!["skull_crossbones".into()]),
            used: Some(vec![
                ("thumbsup".into(), used(2, &[300])),
                ("joy".into(), used(9, &[0, 0])),
                ("sob".into(), used(1, &[])),
            ]),
            reactions: Some(vec![("fire".into(), used(1, &[0]))]),
            ..Default::default()
        },
    )));
    // Used most lately first; even an old use counts for something, but one
    // with no recent uses isn't frequent.
    let lists = &app.state.discord().emojis;
    assert_eq!(lists.frequent, ["joy", "thumbsup"]);
    assert_eq!(lists.reactions, ["fire"]);
    // An update that leaves the uses out didn't change them.
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            favorites: Some(vec!["heart".into()]),
            ..Default::default()
        },
    )));
    let lists = &app.state.discord().emojis;
    assert_eq!(lists.favorites, ["heart"]);
    assert_eq!(lists.frequent, ["joy", "thumbsup"]);
    assert_eq!(lists.reactions, ["fire"]);
}

#[test]
#[cfg(feature = "discord")]
fn another_servers_emoji_and_stickers_need_the_channels_leave() {
    use icebreak_discord_api::service::{Account, Snapshot, Status};
    use icebreak_discord_proto::{
        marked::MarkedServer,
        ready::{
            Channel, Emoji, Overwrite, Server,
            permission::{
                ADD_REACTIONS, READ_MESSAGE_HISTORY, SEND_MESSAGES, USE_EXTERNAL_EMOJIS,
                USE_EXTERNAL_STICKERS, VIEW_CHANNEL,
            },
        },
        stickers::Sticker,
    };
    let mut app = connected();
    let everyone = VIEW_CHANNEL
        | SEND_MESSAGES
        | READ_MESSAGE_HISTORY
        | ADD_REACTIONS
        | USE_EXTERNAL_EMOJIS
        | USE_EXTERNAL_STICKERS;
    let channel = |id: &str, deny| Channel {
        id: id.into(),
        name: id.into(),
        overwrites: std::sync::Arc::new(vec![Overwrite {
            id: "10".into(),
            member: false,
            allow: 0,
            deny,
        }]),
        ..Default::default()
    };
    // Nitro, in "Test", whose #22 denies using other servers' emoji and
    // stickers; "Other" has its own of each.
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        account: Some(Account {
            username: String::new(),
            name: "Alice".into(),
            avatar: String::new(),
            decoration: None,
            nameplate: None,
            premium_type: 2,
            mfa_enabled: false,
            has_email: true,
            nsfw_allowed: false,
            nsfw_commands_in_dms: false,
        }),
        servers: vec![
            MarkedServer::from(Server {
                id: "10".into(),
                name: "Test".into(),
                roles: std::collections::HashMap::from([("10".to_owned(), everyone)]).into(),
                text_channels: vec![
                    channel("21", 0),
                    channel("22", USE_EXTERNAL_EMOJIS | USE_EXTERNAL_STICKERS),
                ],
                ..Default::default()
            }),
            MarkedServer::from(Server {
                id: "30".into(),
                name: "Other".into(),
                emojis: vec![Emoji {
                    id: "5".into(),
                    name: "wave".into(),
                    animated: false,
                    available: true,
                }]
                .into(),
                stickers: std::sync::Arc::new(vec![Sticker {
                    id: "7".into(),
                    name: "Hi".into(),
                    format: 1,
                    unavailable: false,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
        ],
        ..Default::default()
    }));
    let other_usable = |app: &mut Application, room: &str| {
        app.dispatch(Action::SelectRoom(room.into()));
        app.dispatch(Action::Picker(PickerAction::OpenStickers));
        let emoji = app
            .emoji_sets()
            .into_iter()
            .find(|set| set.id == "30")
            .map(|set| set.emoji[0].usable);
        let sticker = app
            .state
            .stickers
            .collections(true)
            .into_iter()
            .find(|collection| collection.id == "30")
            .map(|collection| collection.stickers[0].usable);
        app.dispatch(Action::Picker(PickerAction::CloseStickers));
        (emoji, sticker)
    };
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    assert_eq!(
        other_usable(&mut app, "discord:10:21"),
        (Some(true), Some(true)),
        "with Nitro, where the channel leaves it"
    );
    assert_eq!(
        other_usable(&mut app, "discord:10:22"),
        (Some(false), Some(false)),
        "not where it denies Use External Emojis and Stickers, Nitro or not"
    );
    // emoji_by_id, frequent_reactions and new custom reactions respect Use External Emojis too.
    app.state.discord_mut().emojis.reactions = vec!["5".into()];
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    assert!(
        app.emoji_by_id(&["5"].into_iter().collect())[0].usable,
        "emoji_by_id allows external emoji when channel permits"
    );
    assert!(app.frequent_reactions(4).contains(&"wave:5".to_owned()));
    app.dispatch(Action::SelectRoom("discord:10:22".into()));
    assert!(
        !app.emoji_by_id(&["5"].into_iter().collect())[0].usable,
        "emoji_by_id denies external emoji when channel denies Use External Emojis"
    );
    assert!(
        !app.frequent_reactions(4).contains(&"wave:5".to_owned()),
        "frequent_reactions omits external emoji when Use External Emojis is denied"
    );
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:22".into(),
        messages: timeline(vec![ChatMessage {
            reactions: vec![Reaction {
                key: ":existing:".into(),
                count: 1,
                mine: false,
            }],
            ..message("d:99", false)
        }]),
    }));
    assert!(
        app.dispatch(Action::React {
            item: "d:99".into(),
            key: "wave:5".into(),
        })
        .is_empty(),
        "new external custom emoji reaction is blocked without Use External Emojis"
    );
    assert!(
        matches!(
            app.dispatch(Action::React {
                item: "d:99".into(),
                key: ":existing:".into(),
            })
            .as_slice(),
            [Effect::Backend(Command::Room(RoomCommand::React { key, .. }))] if key == ":existing:"
        ),
        "adding to an existing custom reaction still works"
    );
}

#[test]
#[cfg(feature = "discord")]
fn an_emoji_star_keeps_the_discord_accounts_favourites() {
    let mut app = connected();
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            favorites: Some(vec!["skull_crossbones".into()]),
            ..Default::default()
        },
    )));
    let saved = |effects: Vec<Effect>| -> Option<Vec<String>> {
        effects.into_iter().find_map(|effect| match effect {
            Effect::Backend(Command::Expressions(ExpressionCommand::SetFavoriteEmojis(
                favorites,
            ))) => Some(favorites),
            _ => None,
        })
    };
    // A star puts it last, and Discord keeps them all, in that order.
    assert_eq!(
        saved(app.dispatch(Action::Picker(PickerAction::FavoriteEmoji(
            "1400000000000000300".into()
        )))),
        Some(vec![
            "skull_crossbones".to_owned(),
            "1400000000000000300".to_owned()
        ])
    );
    assert_eq!(
        app.state.discord().emojis.favorites,
        ["skull_crossbones", "1400000000000000300"]
    );
    // Starred again, it goes.
    assert_eq!(
        saved(app.dispatch(Action::Picker(PickerAction::FavoriteEmoji(
            "skull_crossbones".into()
        )))),
        Some(vec!["1400000000000000300".to_owned()])
    );
    // Discord keeps 250 at most, as its client says.
    app.state.discord_mut().emojis.favorites = (0..250).map(|index| index.to_string()).collect();
    assert_eq!(
        saved(app.dispatch(Action::Picker(PickerAction::FavoriteEmoji("joy".into())))),
        None
    );
    assert_eq!(app.state.discord().emojis.favorites.len(), 250);
    assert!(app.state.notice.is_some());
}

#[test]
fn only_as_many_frequent_emoji_as_discord_keeps_stay() {
    let mut app = connected();
    let now = icebreak_text::clock::now_ms();
    let used = (0..100)
        .map(|index| {
            (
                format!("emoji{index:03}"),
                icebreak_model::chat::PlaceUses {
                    total: 100 - index,
                    recent: vec![now],
                },
            )
        })
        .collect();
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            used: Some(used),
            ..Default::default()
        },
    )));
    let frequent = &app.state.discord().emojis.frequent;
    assert_eq!(frequent.len(), 42);
    assert_eq!(frequent[0], "emoji000");
}

#[cfg(feature = "discord")]
#[test]
fn the_accounts_favourite_and_used_stickers_come_with_its_settings() {
    let mut app = discord_server();
    let used = icebreak_model::chat::PlaceUses {
        total: 3,
        recent: vec![icebreak_text::clock::now_ms()],
    };
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            sticker_favorites: Some(vec!["5".into(), "6".into()]),
            stickers_used: Some(vec![("5".into(), used)]),
            ..Default::default()
        },
    )));
    assert_eq!(app.state.stickers.discord_favorites, ["5", "6"]);
    assert_eq!(app.state.stickers.discord_used.len(), 1);
    // An update that leaves them out leaves them be.
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            favorites: Some(vec![]),
            ..Default::default()
        },
    )));
    assert_eq!(app.state.stickers.discord_favorites, ["5", "6"]);
}

#[test]
#[cfg(feature = "discord")]
fn a_sticker_star_is_the_discord_accounts_and_stops_at_its_limit() {
    use icebreak_model::chat::{Sticker, StickerCollection};
    let mut app = discord_server();
    app.state.stickers.packs = vec![StickerCollection {
        id: "1".into(),
        name: "Wumpus".into(),
        cover: String::new(),
        stickers: vec![Sticker {
            id: "7".into(),
            name: "Party".into(),
            usable: true,
            ..Default::default()
        }],
    }];
    app.state.stickers.discord_favorites = vec!["5".into()];
    let saved = |effects: Vec<Effect>| -> Option<Vec<String>> {
        effects.into_iter().find_map(|effect| match effect {
            Effect::Backend(Command::Expressions(ExpressionCommand::SetFavoriteStickers(
                favorites,
            ))) => Some(favorites),
            _ => None,
        })
    };
    // A star puts it last among the account's, and only there: another
    // client's unstar takes it away here too.
    assert_eq!(
        saved(app.dispatch(Action::Picker(PickerAction::FavoriteSticker("7".into())))),
        Some(vec!["5".to_owned(), "7".to_owned()])
    );
    assert!(app.state.stickers.favorites.is_empty());
    assert!(app.state.stickers.is_favorite_sticker("7"));
    app.apply(Event::Expressions(ExpressionEvent::DiscordEmojis(
        icebreak_model::chat::DiscordEmojis {
            sticker_favorites: Some(vec!["5".into()]),
            ..Default::default()
        },
    )));
    assert!(!app.state.stickers.is_favorite_sticker("7"));
    // Discord's client refuses one past 250, and says so.
    app.state.stickers.discord_favorites = (1000..1250).map(|index| index.to_string()).collect();
    assert_eq!(
        saved(app.dispatch(Action::Picker(PickerAction::FavoriteSticker("7".into())))),
        None
    );
    assert_eq!(app.state.stickers.discord_favorites.len(), 250);
    assert!(app.state.notice.is_some());
    assert!(!app.state.stickers.is_favorite_sticker("7"));
}
