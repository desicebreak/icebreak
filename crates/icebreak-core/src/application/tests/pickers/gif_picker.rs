use super::*;

#[test]
fn the_picker_finds_every_emoji_by_id_and_says_which_it_may_use() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Emoji, Server};
    let mut app = connected();
    let emoji = |id: &str, name: &str, animated| Emoji {
        id: id.into(),
        name: name.into(),
        animated,
        available: true,
    };
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Elsewhere".into(),
            emojis: vec![emoji("5", "talk", false), emoji("6", "party", true)].into(),
            ..Default::default()
        })],
        ..Default::default()
    }));
    // Without Nitro, another server's emoji are found, locked.
    let found = app.emoji_by_id(&["6", "7"].into_iter().collect());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, ":party:");
    assert!(found[0].animated && !found[0].usable);
    assert!(found[0].picture.contains("/emojis/6"));
}

#[test]
fn an_emoji_names_the_server_that_lists_it() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Emoji, Server};
    let mut app = connected();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        servers: vec![marked(
            Server {
                id: "10".into(),
                name: "Test".into(),
                emojis: Arc::new(vec![Emoji {
                    id: "77".into(),
                    name: "gg".into(),
                    animated: false,
                    available: true,
                }]),
                ..Default::default()
            },
            &[],
        )],
        ..Default::default()
    }));
    // The server's id as the rail and navigation name it, not Discord's own.
    let server = app.emoji_server("77").expect("the server that lists it");
    assert_eq!(server, "discord:10");
    assert!(app.state.servers.iter().any(|listed| listed.id == server));
    assert_eq!(app.emoji_server("78"), None, "no server lists it");
}

#[test]
fn a_start_asks_for_the_gif_pickers_home_and_favourites_once() {
    let asks = |effects: &[Effect]| {
        effects
            .iter()
            .filter(|effect| {
                matches!(
                    effect,
                    Effect::Backend(Command::Expressions(
                        ExpressionCommand::GifCategories | ExpressionCommand::FavoriteGifs
                    ))
                )
            })
            .count()
    };
    let snapshot = || discord_event(icebreak_discord_api::service::Snapshot::default());
    let mut app = new_application();
    assert_eq!(asks(&app.apply(snapshot())), 2);
    // Discord failing doesn't make every later snapshot ask again; opening the
    // picker does.
    app.apply(Event::Expressions(ExpressionEvent::GifCategories(Err(
        "down".into(),
    ))));
    app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Err(
        "down".into(),
    ))));
    assert_eq!(asks(&app.apply(snapshot())), 0);
}

#[test]
fn discords_list_of_favourite_gifs_is_what_is_fetched_ahead() {
    use icebreak_model::chat::{FavoriteGif, Gif};
    let mut app = new_application();
    let gif = |name: &str, src: &str| Gif {
        url: format!("https://klipy.com/gifs/{name}"),
        src: src.into(),
        ..Default::default()
    };
    let favorite = |name: &str, src: &str| FavoriteGif::of(&gif(name, src), &[]);
    // The list kept on disk may be out of date, and fetches nothing.
    let kept = app.apply(Event::Expressions(ExpressionEvent::KeptFavoriteGifs(vec![
        favorite("old", "old.webp"),
    ])));
    assert!(kept.is_empty());
    // Each picture once, even when the gateway and settings request agree.
    let favorites = vec![
        favorite("one", "one.webp"),
        favorite("again", "one.webp"),
        favorite("two", "two.webp"),
        favorite("none", ""),
    ];
    let came = |list| Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(list)));
    let effects = app.apply(came(favorites.clone()));
    let version = app.state.favorite_gifs_changed;
    assert!(app.apply(came(favorites)).is_empty());
    assert_eq!(app.state.favorite_gifs_changed, version);
    assert!(!app.apply(came(vec![])).is_empty());
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Expressions(ExpressionCommand::PrefetchFavorites { urls, decode })) ]
            if urls == &["one.webp", "two.webp"] && decode.len() == 2
    ));
}

#[test]
fn every_favourites_picture_is_held_whether_the_picker_is_open_or_not() {
    use icebreak_model::chat::{FavoriteGif, Gif};
    let mut app = connected();
    let gif = |name: &str| Gif {
        url: format!("https://klipy.com/gifs/{name}"),
        src: format!("{name}.webp"),
        ..Default::default()
    };
    let list = ["one", "two"].map(|name| FavoriteGif::of(&gif(name), &[]));
    app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(
        list.to_vec()
    ))));
    let came = |app: &mut Application, src: &str| {
        app.apply(Event::Expressions(ExpressionEvent::GifPicture {
            url: src.into(),
            picture: Some(Arc::new(Picture::default())),
        }));
    };
    // They come with no tile asking; one nobody listed is let go of.
    for src in ["one.webp", "two.webp", "stray.webp"] {
        came(&mut app, src);
    }
    let held = |app: &Application| {
        let mut held: Vec<_> = app.state.gifs.pictures.keys().cloned().collect();
        held.sort();
        held
    };
    assert_eq!(held(&app), ["one.webp", "two.webp"]);
    app.state.gifs.open = true;
    app.dispatch(Action::Picker(PickerAction::GifsShown {
        shown: vec![("other.webp".into(), 206, 141)],
        near_end: false,
    }));
    assert_eq!(held(&app), ["one.webp", "other.webp", "two.webp"]);
    app.dispatch(Action::Picker(PickerAction::CloseGifs));
    assert_eq!(held(&app), ["one.webp", "two.webp"]);
    let holds = |effects: &[Effect]| {
        effects.iter().any(|effect| {
            matches!(effect, Effect::Backend(Command::Expressions(
                ExpressionCommand::PrefetchFavorites { decode, .. })) if decode.len() == 2)
        })
    };
    assert!(!holds(&app.dispatch(Action::HoldPictures)), "still held");
    // While memory is short they go, and come back once it isn't.
    app.release_unshown_pictures(vec![]);
    assert!(held(&app).is_empty() && !app.state.gifs.held);
    assert!(holds(&app.dispatch(Action::HoldPictures)));
    assert!(!holds(&app.dispatch(Action::HoldPictures)), "on their way");
}

#[test]
fn resting_on_a_terms_card_searches_before_the_click() {
    let mut app = connected();
    app.state.gifs.open = true;
    let asks = |effects: &[Effect], term: &str| {
        effects.iter().any(|effect| {
            matches!(effect, Effect::Backend(Command::Expressions(
                ExpressionCommand::Gifs(Some(query)))) if query == term)
        })
    };
    let ahead = app.dispatch(Action::Picker(PickerAction::AheadGifs(Some(
        "happy".into(),
    ))));
    assert!(asks(&ahead, "happy"));
    assert_eq!(app.state.gifs.view, GifView::Home, "the home stays");
    // The click finds the search asked for, and so does resting there again.
    let again = app.dispatch(Action::Picker(PickerAction::AheadGifs(Some(
        "happy".into(),
    ))));
    assert!(again.is_empty());
    let click = app.dispatch(Action::Picker(PickerAction::SearchGifCategory(
        "happy".into(),
    )));
    assert!(click.is_empty());
    // Off the home, its results are what's on screen.
    let elsewhere = app.dispatch(Action::Picker(PickerAction::AheadGifs(Some("sad".into()))));
    assert!(elsewhere.is_empty());
}

#[test]
fn no_favourite_gifs_left_still_lets_go_of_those_kept() {
    let mut app = new_application();
    let effects = app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(
        vec![],
    ))));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Expressions(ExpressionCommand::PrefetchFavorites { urls, .. }))]
            if urls.is_empty()
    ));
}

#[test]
fn favourite_gifs_show_from_disk_and_stars_wait_for_discords() {
    use icebreak_model::chat::{FavoriteGif, Gif};
    let mut app = connected();
    let gif = Gif {
        url: "https://klipy.com/gifs/cat-9100".into(),
        src: "https://static.klipy.com/cat.webp".into(),
        width: 200,
        height: 100,
        ..Default::default()
    };
    let with_gif = ChatMessage {
        attachments: vec![icebreak_model::chat::Attachment {
            name: "cat.webp".into(),
            size: None,
            image: true,
            dimensions: Some((200, 100)),
            preview: None,
            preview_failed: false,
            placement: icebreak_model::chat::Placement::Message,
            from_embed: false,
            gif: Some(gif.clone()),
            spoiler: false,
            video: false,
            audio: false,
            url: None,
            description: None,
        }],
        ..message("e:$1", false)
    };
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Online,
        servers: vec![MarkedServer::from(icebreak_discord_proto::ready::Server {
            id: "10".into(),
            name: "Test".into(),
            text_channels: vec![icebreak_discord_proto::ready::Channel {
                id: "21".into(),
                name: "general".into(),
                ..Default::default()
            }],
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
        messages: timeline(vec![with_gif]),
    }));
    assert!(app.state.message("e:$1").is_some());
    let backend = |effects: Vec<Effect>| -> Vec<Command> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(command) => Some(command),
                _ => None,
            })
            .collect()
    };

    // The start asked for the favourites already, so pointing at the star asks
    // for nothing more; those kept on disk show until Discord's come.
    let asked = backend(app.dispatch(Action::Picker(PickerAction::LoadFavoriteGifs)));
    assert!(asked.is_empty(), "the start asked for the favourites");
    let other = |name: &str| Gif {
        url: format!("https://klipy.com/gifs/{name}"),
        src: format!("https://static.klipy.com/{name}.webp"),
        ..gif.clone()
    };
    let old = FavoriteGif::of(&other("old"), &[]);
    app.apply(Event::Expressions(ExpressionEvent::KeptFavoriteGifs(vec![
        old.clone(),
    ])));
    assert!(app.state.is_favorite_gif(&old.url));
    // A click meanwhile shows at once, and waits for Discord's favourites,
    // so what another client changed meanwhile stays.
    let star = || {
        Action::Picker(PickerAction::FavoriteMessageGif {
            item: "e:$1".into(),
            index: 0,
        })
    };
    let changed = app.state.favorite_gifs_changed;
    assert!(backend(app.dispatch(star())).is_empty());
    assert!(app.state.is_favorite_gif(&gif.url));
    assert!(app.state.favorite_gifs_changed > changed);
    let elsewhere = FavoriteGif::of(&other("new"), &[]);
    let saved = backend(
        app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(vec![
            elsewhere.clone(),
        ])))),
    );
    // Their pictures are fetched ahead as well, which
    // `discords_list_of_favourite_gifs_is_what_is_fetched_ahead` covers; what
    // Discord is told is the set of favourites.
    let sent = saved
        .iter()
        .find_map(|command| match command {
            Command::Expressions(ExpressionCommand::SetFavoriteGifs(favorites)) => Some(favorites),
            _ => None,
        })
        .expect("the favourites are sent to Discord");
    assert_eq!(
        sent,
        &[
            elsewhere.clone(),
            FavoriteGif::of(&gif, std::slice::from_ref(&elsewhere))
        ]
    );
    assert!(app.state.is_favorite_gif(&gif.url) && !app.state.is_favorite_gif(&old.url));
    // Those kept on disk don't replace Discord's.
    app.apply(Event::Expressions(ExpressionEvent::KeptFavoriteGifs(vec![
        old,
    ])));
    assert!(app.state.is_favorite_gif(&elsewhere.url));

    // Its star again takes it out.
    let saved = backend(app.dispatch(star()));
    assert!(matches!(
        saved.as_slice(),
        [Command::Expressions(ExpressionCommand::SetFavoriteGifs(favorites))] if favorites == &[elsewhere]
    ));
    assert!(backend(app.dispatch(Action::Picker(PickerAction::LoadFavoriteGifs))).is_empty());
}

#[test]
fn the_gif_picker_searches_sends_and_keeps_favorites() {
    use icebreak_discord_proto::ready::{Channel, Server};
    use icebreak_model::chat::{FavoriteGif, Gif, GifCategory};
    let mut app = connected();
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Online,
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Test".into(),
            text_channels: vec![Channel {
                id: "21".into(),
                name: "general".into(),
                ..Default::default()
            }],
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
    assert!(app.state.can_pick_gifs());
    let gif = |name: &str| Gif {
        id: Some(format!("id-{name}")),
        url: format!("https://klipy.com/gifs/{name}"),
        src: format!("https://static.klipy.com/{name}.webp"),
        width: 200,
        height: 100,
        ..Default::default()
    };
    let backend = |effects: Vec<Effect>| -> Vec<Command> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(command) => Some(command),
                _ => None,
            })
            .collect()
    };

    // The start asked for the home and the favourites so their pictures could
    // be fetched ahead; opening asks for nothing more.
    let asked = backend(app.dispatch(Action::Picker(PickerAction::OpenGifs)));
    assert!(
        asked.is_empty(),
        "the start asked for the home and the favourites"
    );
    app.apply(Event::Expressions(ExpressionEvent::GifCategories(Ok((
        vec![GifCategory {
            name: "happy".into(),
            src: "https://static.klipy.com/happy.webp".into(),
        }],
        Some(gif("trend")),
    )))));
    app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(
        vec![],
    ))));
    app.dispatch(Action::Picker(PickerAction::CloseGifs));
    assert!(backend(app.dispatch(Action::Picker(PickerAction::OpenGifs))).is_empty());

    // A term's tile searches for it; the results show, their pictures load
    // only while in sight, and a short list suggests other terms.
    let asked = backend(app.dispatch(Action::Picker(PickerAction::SearchGifCategory(
        "happy".into(),
    ))));
    assert!(matches!(
        asked.as_slice(),
        [Command::Expressions(ExpressionCommand::Gifs(Some(query)))] if query == "happy"
    ));
    assert_eq!(app.state.gifs.view, GifView::Search);
    app.apply(Event::Expressions(ExpressionEvent::Gifs {
        query: Some("happy".into()),
        result: Ok(vec![gif("cat"), gif("dog")]),
    }));
    let shown = |names: &[&str]| -> Vec<(String, u32, u32)> {
        names
            .iter()
            .map(|name| (format!("https://static.klipy.com/{name}.webp"), 231, 115))
            .collect()
    };
    let asked = backend(app.dispatch(Action::Picker(PickerAction::GifsShown {
        shown: shown(&["cat", "dog"]),
        near_end: true,
    })));
    let [
        Command::Expressions(ExpressionCommand::GifPicture { cancelled: cat, .. }),
        Command::Expressions(ExpressionCommand::GifPicture { cancelled: dog, .. }),
        Command::Expressions(ExpressionCommand::GifSuggestions(query)),
    ] = asked.as_slice()
    else {
        panic!("both previews and the suggestions are requested");
    };
    assert_eq!(query, "happy");
    assert!(
        backend(app.dispatch(Action::Picker(PickerAction::GifsShown {
            shown: shown(&["dog"]),
            near_end: true,
        })))
        .is_empty()
    );
    assert_eq!(app.state.gifs.pictures.len(), 1, "cat's picture goes");
    assert!(*cat.borrow(), "the tile that scrolled away stops waiting");
    assert!(!*dog.borrow(), "the tile still in sight keeps its load");

    // A picture whose tile grows past a tenth, as the picker widens, is
    // fetched again larger, once; the smaller one shows until it comes.
    let src = gif("dog").src;
    let came = |app: &mut Application, width: u32, picture: bool| {
        app.apply(Event::Expressions(ExpressionEvent::GifPicture {
            url: src.clone(),
            picture: picture.then(|| {
                Arc::new(Picture {
                    width,
                    height: width / 2,
                    ..Default::default()
                })
            }),
        }));
    };
    let shown_width = |app: &Application| match &app.state.gifs.pictures[&src].picture {
        GifPicture::Shown(picture) => picture.width,
        other => panic!("{other:?}"),
    };
    let sized = |app: &mut Application, width: u32, height: u32| {
        backend(app.dispatch(Action::Picker(PickerAction::GifsShown {
            shown: vec![(src.clone(), width, height)],
            near_end: true,
        })))
    };
    came(&mut app, 231, true);
    assert!(
        sized(&mut app, 250, 124).is_empty(),
        "a tenth larger isn't worth it"
    );
    assert!(matches!(
        sized(&mut app, 293, 146).as_slice(),
        [Command::Expressions(ExpressionCommand::GifPicture {
            width: 293,
            height: 146,
            ..
        })]
    ));
    assert!(sized(&mut app, 293, 146).is_empty());
    assert_eq!(shown_width(&app), 231);
    // One that doesn't come, or comes no larger, leaves the one shown.
    came(&mut app, 0, false);
    came(&mut app, 231, true);
    assert_eq!(shown_width(&app), 231);
    came(&mut app, 293, true);
    assert_eq!(shown_width(&app), 293);
    // A picture smaller than its tile keeps its own size, so a still larger
    // tile asks for none.
    assert_eq!(sized(&mut app, 400, 200).len(), 1);
    came(&mut app, 300, true);
    assert!(sized(&mut app, 600, 300).is_empty());

    // Starring keeps the GIF among the favourites on Discord, the newest
    // first.
    let saved = backend(app.dispatch(Action::Picker(PickerAction::FavoriteGif(gif("dog").url))));
    assert!(matches!(
        saved.as_slice(),
        [
            Command::Expressions(ExpressionCommand::SetFavoriteGifs(favorites)),
            Command::Expressions(ExpressionCommand::PrefetchFavorites { urls, .. }),
        ] if favorites == &[FavoriteGif::of(&gif("dog"), &[])] && urls == &[gif("dog").src]
    ));
    assert!(app.state.is_favorite_gif(&gif("dog").url));
    let pending = backend(app.dispatch(Action::Picker(PickerAction::GifsShown {
        shown: shown(&["cat", "dog"]),
        near_end: false,
    })));
    let [Command::Expressions(ExpressionCommand::GifPicture { cancelled, .. })] =
        pending.as_slice()
    else {
        panic!("cat's picture went as it scrolled away");
    };

    // A click sends the page as its own message and reports the pick; the
    // picker closes, letting go of its pictures but the favourite's.
    let sent = backend(app.dispatch(Action::Picker(PickerAction::PickGif {
        url: gif("cat").url,
        insert: false,
    })));
    assert!(matches!(
        sent.as_slice(),
        [
            ..,
            Command::Room(RoomCommand::Send { room, body, reply: None, files, .. }),
            Command::Expressions(ExpressionCommand::GifPicked { id, query }),
        ] if room == "discord:10:21" && body == &gif("cat").url && files.is_empty()
            && id == "id-cat" && query == "happy"
    ));
    assert!(!app.state.gifs.open);
    let held: Vec<_> = app.state.gifs.pictures.keys().collect();
    assert_eq!(held, [&gif("dog").src]);
    assert!(*cancelled.borrow(), "closing cancels pending preview work");
    // The search stays for next time.
    assert_eq!(app.state.gifs.query, "happy");

    // Shift and a click puts the page in the message instead.
    app.dispatch(Action::SetDraft("Look".into()));
    app.dispatch(Action::Picker(PickerAction::OpenGifs));
    app.dispatch(Action::Picker(PickerAction::PickGif {
        url: gif("dog").url,
        insert: true,
    }));
    assert_eq!(app.state.draft(), "Look https://klipy.com/gifs/dog");

    // Favourites changed elsewhere replace these; starring one again takes
    // it out.
    app.apply(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(vec![
        FavoriteGif::of(&gif("dog"), &[]),
        FavoriteGif {
            order: 7,
            ..FavoriteGif::of(&gif("wave"), &[])
        },
    ]))));
    app.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Favorites)));
    let shown: Vec<&str> = app
        .state
        .shown_favorite_gifs()
        .iter()
        .map(|favorite| favorite.url.as_str())
        .collect();
    assert_eq!(shown, [gif("wave").url, gif("dog").url]);
    let saved = backend(app.dispatch(Action::Picker(PickerAction::FavoriteGif(gif("wave").url))));
    assert!(matches!(
        saved.as_slice(),
        [Command::Expressions(ExpressionCommand::SetFavoriteGifs(favorites))] if favorites.len() == 1
    ));
}
