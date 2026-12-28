use super::*;

#[test]
fn emoji_prefetch_fills_partial_accounts_without_repeating_picker_requests() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Emoji, Server};
    let mut app = connected();
    let snapshot = |ids: &[&str]| {
        discord_event(Snapshot {
            status: Status::Online,
            servers: vec![MarkedServer::from(Server {
                id: "10".into(),
                name: "Test".into(),
                emojis: ids
                    .iter()
                    .map(|id| Emoji {
                        id: (*id).into(),
                        name: format!("emoji_{id}"),
                        available: true,
                        animated: false,
                    })
                    .collect::<Vec<_>>()
                    .into(),
                ..Default::default()
            })],
            ..Default::default()
        })
    };
    let prefetched = |effects: Vec<Effect>| -> Vec<String> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::Media(MediaCommand::WarmPictures(urls))) => Some(urls),
                _ => None,
            })
            .flatten()
            .filter(|url| url.contains("/emojis/"))
            .collect()
    };
    // An early snapshot with no emoji must not mark the whole account done.
    assert!(prefetched(app.apply(snapshot(&[]))).is_empty());
    let first = prefetched(app.apply(snapshot(&["5"])));
    assert_eq!(first.len(), 1);
    assert!(first[0].contains("/emojis/5.webp"));
    assert!(prefetched(app.dispatch(Action::CacheEmojiPictures)).is_empty());
    assert!(prefetched(app.apply(snapshot(&["5"]))).is_empty());
    // A later snapshot adds an emoji; only that picture is queued.
    let added = prefetched(app.apply(snapshot(&["5", "6"])));
    assert_eq!(added.len(), 1);
    assert!(added[0].contains("/emojis/6.webp"));
    assert!(prefetched(app.dispatch(Action::CacheEmojiPictures)).is_empty());
    // None counts as asked for until it comes, so that a tile showing one
    // before then asks for it at once; and then it stays, whatever closes.
    assert!(!app.picture_requested(&first[0]));
    app.apply(Event::Media(MediaEvent::Picture {
        url: first[0].clone(),
        picture: std::sync::Arc::new(Picture::default()),
    }));
    app.dispatch(Action::UnloadEmojiPictures);
    app.dispatch(Action::KeepEmojiPictures(vec![]));
    assert!(app.state.pictures.contains_key(&first[0]));
    // Let go of while memory is short, they're warmed again once it isn't,
    // or once the picker opens.
    for again in [Action::HoldPictures, Action::CacheEmojiPictures] {
        app.release_unshown_pictures(vec![]);
        assert!(app.state.pictures.is_empty());
        assert!(prefetched(app.apply(snapshot(&["5", "6"]))).is_empty());
        assert_eq!(prefetched(app.dispatch(again)).len(), 2);
        assert!(prefetched(app.dispatch(Action::HoldPictures)).is_empty());
    }
}

#[test]
fn more_emoji_than_are_held_wait_on_the_disk() {
    let mut app = connected();
    let url = |id: usize| format!("https://cdn.discordapp.com/emojis/{id}.png?size=64");
    let effects = app.warm_pictures((0..6010).map(url).collect());
    let [
        Effect::Backend(Command::Media(MediaCommand::WarmPictures(held))),
        Effect::Backend(Command::Media(MediaCommand::PrefetchPictures(rest))),
    ] = effects.as_slice()
    else {
        panic!("some are held and the rest fetched");
    };
    assert_eq!((held.len(), rest.len()), (6000, 10));
    // Stickers have room of their own.
    let sticker = "https://cdn.discordapp.com/stickers/7.png?size=96".to_owned();
    assert!(matches!(
        app.warm_pictures(vec![sticker]).as_slice(),
        [Effect::Backend(Command::Media(MediaCommand::WarmPictures(
            _
        )))]
    ));
}

#[test]
fn server_icons_are_fetched_ahead_once_for_the_pickers_rails() {
    use icebreak_discord_proto::ready::Server;
    let mut app = connected();
    let icon = "https://cdn.discordapp.com/icons/10/abc.png?size=128".to_string();
    let snapshot = || {
        discord_event(icebreak_discord_api::service::Snapshot {
            status: icebreak_discord_api::service::Status::Online,
            servers: vec![MarkedServer::from(Server {
                id: "10".into(),
                name: "Test".into(),
                icon: Some(icon.clone()),
                ..Default::default()
            })],
            ..Default::default()
        })
    };
    let asked = |effects: &[Effect], url: &str| {
        effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::Backend(Command::Media(MediaCommand::PrefetchPictures(urls)))
                    if urls == &[url.to_owned()]
            )
        })
    };
    // The rails show every server's icon, so they are fetched ahead.
    let first = app.apply(snapshot());
    assert!(asked(&first, &icon), "the server's icon is fetched ahead");
    // Each is fetched once, not on every snapshot.
    let again = app.apply(snapshot());
    assert!(!asked(&again, &icon));
}

#[test]
fn the_sticker_picker_opens_sends_and_lists_the_servers_stickers() {
    use icebreak_discord_proto::ready::{Channel, Server};
    use icebreak_model::chat::{Sticker, StickerCollection};
    use std::sync::Arc;
    let mut app = connected();
    let at_start = app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Online,
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Test".into(),
            text_channels: vec![Channel {
                id: "21".into(),
                name: "general".into(),
                ..Default::default()
            }],
            stickers: Arc::new(vec![
                icebreak_discord_proto::stickers::Sticker {
                    id: "5".into(),
                    name: "Wave".into(),
                    format: 1,
                    unavailable: false,
                    ..Default::default()
                },
                // One the server's boosts no longer cover, which isn't listed.
                icebreak_discord_proto::stickers::Sticker {
                    id: "8".into(),
                    name: "Gone".into(),
                    format: 1,
                    unavailable: true,
                    ..Default::default()
                },
            ]),
            ..Default::default()
        })],
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![]),
    }));
    let backend = |effects: Vec<Effect>| -> Vec<Command> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(command) => Some(command),
                _ => None,
            })
            .collect()
    };
    let wave = "https://cdn.discordapp.com/stickers/5.png?size=96";
    assert!(app.state.can_pick_stickers());
    // A start asks Discord for its default packs and fetches the pictures of
    // the stickers the snapshot gave every server ahead, those its boosts
    // cover; no server's list is asked for, as READY gave them. The GIFs'
    // picker is asked for at the same start, so only the stickers' asks are
    // read here.
    let at_start: Vec<Command> = backend(at_start)
        .into_iter()
        .filter(|command| match command {
            Command::Expressions(ExpressionCommand::StickerPacks) => true,
            Command::Media(MediaCommand::WarmPictures(urls)) => {
                urls.iter().any(|url| url.contains("/stickers/"))
            }
            _ => false,
        })
        .collect();
    assert!(
        matches!(
            at_start.as_slice(),
            [
                Command::Expressions(ExpressionCommand::StickerPacks),
                Command::Media(MediaCommand::WarmPictures(urls)),
            ] if urls == &[wave.to_owned()]
        ),
        "a start asks for the packs and fetches the servers' stickers ahead"
    );
    // A snapshot that leaves the list as it was fetches nothing again.
    assert!(
        app.state.stickers.servers.is_empty(),
        "a closed picker holds no list"
    );

    // Opening lists the stickers the snapshot gave, without asking Discord;
    // their pictures were fetched ahead already.
    let asked = backend(app.dispatch(Action::Picker(PickerAction::OpenStickers)));
    assert!(asked.is_empty(), "the list and its pictures were there");
    assert_eq!(
        app.state
            .stickers
            .servers
            .iter()
            .find(|server| server.id == "10")
            .map(|server| {
                (
                    server.name.as_str(),
                    server
                        .stickers
                        .iter()
                        .map(|sticker| sticker.name.as_str())
                        .collect::<Vec<_>>(),
                )
            }),
        Some(("Test", vec!["Wave"]))
    );

    // The packs come, whose pictures are fetched ahead too.
    let packs = vec![StickerCollection {
        id: "1".into(),
        name: "Wumpus".into(),
        cover: String::new(),
        stickers: vec![Sticker {
            id: "7".into(),
            name: "Party".into(),
            format: 1,
            picture: "https://cdn.discordapp.com/stickers/7.png?size=96".into(),
            usable: true,
            ..Default::default()
        }],
    }];
    // The packs a start kept show at once, and their pictures are fetched
    // ahead then too; Discord's answer asks for none again.
    let kept = backend(
        app.apply(Event::Expressions(ExpressionEvent::KeptStickerPacks(
            packs.clone(),
        ))),
    );
    assert!(
        matches!(
            kept.as_slice(),
            [Command::Media(MediaCommand::WarmPictures(urls))]
                if urls == &["https://cdn.discordapp.com/stickers/7.png?size=96"]
        ),
        "a start fetches the kept packs' pictures ahead"
    );
    let fetched = backend(app.apply(Event::Expressions(ExpressionEvent::StickerPacks(Ok(packs)))));
    assert!(
        fetched.is_empty(),
        "every picture was fetched ahead already"
    );
    let listed: Vec<String> = app
        .state
        .stickers
        .collections(false)
        .iter()
        .map(|collection| collection.name.clone())
        .collect();
    // Every server's stickers, and Discord's packs; nothing was sent or used
    // yet, so there is no Frequently Used to make up.
    assert_eq!(listed, ["Test", "Wumpus"]);
    fn usable(app: &Application, nitro: bool, collection: &str) -> bool {
        app.state
            .stickers
            .collections(nitro)
            .into_iter()
            .find(|listed| listed.name == collection)
            .is_some_and(|listed| listed.stickers.iter().all(|sticker| sticker.usable))
    }
    assert!(
        usable(&app, false, "Test"),
        "the open server's stickers are usable"
    );
    // Discord's packs are anyone's, as its client has them.
    assert!(
        usable(&app, false, "Wumpus"),
        "Discord's packs need no Nitro"
    );
    assert!(usable(&app, true, "Wumpus"));
    // Another server's stickers need Nitro: in a DM, none is the open one's.
    app.state.stickers.server_for = None;
    app.state.stickers.external = true;
    assert!(
        !usable(&app, false, "Test"),
        "another server's stickers need Nitro"
    );
    assert!(usable(&app, true, "Test"));
    app.state.stickers.server_for = Some("10".into());
    let with_nitro: Vec<String> = app
        .state
        .stickers
        .collections(true)
        .iter()
        .map(|collection| collection.name.clone())
        .collect();
    assert_eq!(with_nitro, ["Test", "Wumpus"]);

    // A click sends the sticker as a message of its own, and the picker
    // closes, letting go of its lists. While the composer
    // replies, it goes as the reply, without the ping when that's off, as
    // Discord's client sends it.
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![message("d:3", false)]),
    }));
    app.dispatch(Action::Reply("d:3".into()));
    app.dispatch(Action::ReplyPing(false));
    let sent = backend(app.dispatch(Action::Picker(PickerAction::PickSticker("5".into()))));
    assert!(matches!(
        sent.as_slice(),
        [Command::Expressions(ExpressionCommand::SendSticker { room, id, reply: Some(reply), quiet_reply: true })]
            if room == "discord:10:21" && id == "5" && reply == "d:3"
    ));
    assert!(
        app.state.compose().is_some(),
        "the reply bar stays until Discord takes the sticker"
    );
    assert!(!app.state.stickers.open);
    assert!(app.state.stickers.servers.is_empty());
    // The rest is read with the picker open again.
    app.dispatch(Action::Picker(PickerAction::OpenStickers));

    // A sticker that couldn't be sent says why in the room.
    app.apply(Event::Expressions(ExpressionEvent::StickerSent {
        room: "discord:10:21".into(),
        result: Err("Couldn't send the sticker: no".into()),
    }));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Couldn't send the sticker: no")
    );
    assert!(
        app.state.compose().is_some(),
        "a failed one keeps the reply"
    );
    app.apply(Event::Expressions(ExpressionEvent::StickerSent {
        room: "discord:10:21".into(),
        result: Ok(()),
    }));
    assert!(app.state.compose().is_none(), "the reply was sent");

    // Sending a sticker counts it, and Frequently Used lists it first.
    let frequent: Vec<String> = app
        .state
        .stickers
        .collections(false)
        .iter()
        .map(|collection| collection.name.clone())
        .collect();
    assert_eq!(
        frequent.first().map(String::as_str),
        Some("Frequently Used"),
        "the sticker sent lists under Frequently Used first"
    );
    assert_eq!(app.sticker_uses().len(), 1);
    assert!(app.sticker_uses()[0].uses >= 1);

    // The search keeps the stickers whose names hold it, and Enter picks the
    // first of those.
    app.dispatch(Action::Picker(PickerAction::SearchStickers("part".into())));
    let found: Vec<(String, Vec<String>)> = app
        .state
        .stickers
        .collections(true)
        .into_iter()
        .map(|collection| {
            (
                collection.name,
                collection
                    .stickers
                    .iter()
                    .map(|sticker| sticker.name.clone())
                    .collect(),
            )
        })
        .collect();
    // A search lists the matches alone, in one list.
    assert_eq!(
        found,
        [("Search results".to_string(), vec!["Party".to_string()])]
    );
    app.dispatch(Action::Picker(PickerAction::SearchStickers(String::new())));
    assert_eq!(
        app.state.stickers.collections(true).len(),
        3,
        "Frequently Used, the server's stickers and the pack's"
    );
}
