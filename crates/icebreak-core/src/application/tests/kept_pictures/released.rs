use super::*;
use icebreak_model::chat::CustomEmoji;

#[test]
fn released_discover_pictures_ignore_late_results_until_requested_again() {
    let mut app = new_application();
    let icon = |i| format!("https://cdn.discordapp.com/icons/{i}/test.png");
    for i in 0..100 {
        app.dispatch(Action::LoadPictures(vec![icon(i)]));
        let effects = app.dispatch(Action::ReleasePictures(vec![icon(i)]));
        assert!(matches!(effects.as_slice(),
            [Effect::Backend(Command::Media(MediaCommand::CancelPictures(urls)))]
                if *urls == [icon(i)]
        ));
    }
    assert!(app.requested_pictures.is_empty());
    let late = || {
        Event::Media(MediaEvent::Picture {
            url: icon(0),
            picture: Arc::new(Picture::default()),
        })
    };
    app.apply(late());
    app.apply(late());
    assert!(app.state.pictures.is_empty());
    app.dispatch(Action::LoadPictures(vec![icon(0)]));
    app.apply(late());
    assert!(app.state.pictures.contains_key(&icon(0)));
}

#[test]
fn custom_emoji_are_requested_only_for_nearby_messages_and_stale_views_are_ignored() {
    let asked = |effects: Vec<Effect>| -> Vec<String> {
        effects
            .into_iter()
            .flat_map(|effect| match effect {
                Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) => urls,
                _ => vec![],
            })
            .collect()
    };
    let mut app = connected();
    let messages: Vec<_> = (0..100)
        .map(|index| ChatMessage {
            emoji: vec![CustomEmoji {
                picture: format!("emoji/{index}"),
                text: ":test:".into(),
                id: index.to_string(),
                animated: false,
                usable: true,
            }],
            ..message(&format!("e:${index}"), false)
        })
        .collect();
    assert!(
        asked(app.apply(Event::Room(RoomEvent::Timeline {
            room: "dm".into(),
            messages: timeline(messages)
        })))
        .is_empty()
    );
    let view = |room: &str, from, until| {
        Action::Overlay(OverlayAction::VisibleMessages {
            room: room.into(),
            items: (from..until).map(|index| format!("e:${index}")).collect(),
            at_end: false,
        })
    };
    assert_eq!(asked(app.dispatch(view("dm", 90, 100))).len(), 10);
    assert!(asked(app.dispatch(view("dm", 90, 100))).is_empty());
    assert!(app.dispatch(view("old-room", 0, 10)).is_empty());
    assert_eq!(asked(app.dispatch(view("dm", 0, 10))).len(), 10);
    assert!(asked(app.dispatch(Action::SetDraft("Hi".into()))).is_empty());
}

#[test]
fn closed_channels_keep_metadata_without_pinning_previews() {
    let picture = Arc::new(Picture::default());
    let with_picture = |index: usize| ChatMessage {
        attachments: vec![icebreak_model::chat::Attachment {
            name: "a.png".into(),
            size: None,
            image: true,
            dimensions: None,
            preview: Some(picture.clone()),
            preview_failed: false,
            placement: icebreak_model::chat::Placement::Message,
            from_embed: false,
            gif: None,
            spoiler: false,
            video: false,
            audio: false,
            url: None,
            description: None,
        }],
        ..message(&format!("e:${index}"), false)
    };
    let rows: Vec<_> = (0..icebreak_model::chat::KEPT_MESSAGES + 50)
        .map(|id| Arc::new(with_picture(id)))
        .collect();
    let kept = shelved(&rows);
    assert_eq!(kept.len(), icebreak_model::chat::KEPT_MESSAGES);
    assert_eq!(kept[0].id, "e:$50", "the oldest went");
    let previews: Vec<bool> = kept
        .iter()
        .map(|message| message.attachments[0].preview.is_some())
        .collect();
    assert!(
        previews.iter().all(|shown| !shown),
        "remembered UI metadata does not pin decoded previews"
    );
    let plain = [Arc::new(message("e:$plain", false))];
    assert!(
        Arc::ptr_eq(&shelved(&plain)[0], &plain[0]),
        "rows without previews aren't copied"
    );
}

#[test]
fn pictures_off_screen_go_once_many_have_arrived() {
    let mut app = connected();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![ChatMessage {
            avatar: Some("ann.png".into()),
            ..message("e:$ann", false)
        }]),
    }));
    let arrive = |app: &mut Application, url: String| {
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    };
    app.dispatch(Action::LoadPictures(vec!["ann.png".into()]));
    arrive(&mut app, "ann.png".into());
    // The emoji picker asks for a server's custom emoji all at once.
    let emoji = "https://cdn.discordapp.com/emojis/5.png?size=64";
    app.requested_pictures.insert(emoji.into());
    arrive(&mut app, emoji.into());
    // The last of these is one more than are kept, the emoji aside.
    for index in 0..KEPT_PICTURES {
        app.requested_pictures.insert(format!("{index}.png"));
        arrive(&mut app, format!("{index}.png"));
    }
    assert_eq!(
        app.state.pictures.len(),
        2,
        "all but the one on screen and the custom emoji went"
    );
    assert!(app.state.pictures.contains_key("ann.png"));
    assert!(app.state.pictures.contains_key(emoji));
    assert!(app.requested_pictures.contains(emoji));
    assert!(
        !app.requested_pictures.contains("1.png"),
        "asked for again when shown"
    );
    assert_eq!(app.state.picture_changes, KEPT_PICTURES as u64 + 2);
}

#[test]
fn decorations_and_nameplates_stay_while_their_people_show() {
    let mut app = connected();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![ChatMessage {
            avatar: Some("ann.png".into()),
            decoration: Some("ring.png".into()),
            ..message("e:$ann", false)
        }]),
    }));
    app.state.members = Some(Ok(Arc::new(vec![ChatMember {
        bot: false,
        decoration: Some("bobs-ring.png".into()),
        nameplate: Some(icebreak_model::chat::Nameplate {
            picture: "plate.png".into(),
            colors: Some([0x730bc8, 0x972fed]),
        }),
        ..member("@bob", "Bob")
    }])));
    for url in ["ring.png", "bobs-ring.png", "plate.png"]
        .into_iter()
        .map(String::from)
        .chain((0..=KEPT_PICTURES).map(|index| format!("{index}.png")))
    {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    }
    for shown in ["ring.png", "bobs-ring.png", "plate.png"] {
        assert!(app.state.pictures.contains_key(shown), "{shown} stays");
    }
    assert!(!app.state.pictures.contains_key("0.png"));
}

#[test]
fn hidden_nameplates_are_not_kept_with_the_pictures_on_screen() {
    let mut app = connected();
    app.state.members = Some(Ok(Arc::new(vec![ChatMember {
        decoration: Some("bobs-ring.png".into()),
        nameplate: Some(icebreak_model::chat::Nameplate {
            picture: "plate.png".into(),
            colors: None,
        }),
        ..member("@bob", "Bob")
    }])));
    app.dispatch(Action::HideNameplates(true));
    for url in ["bobs-ring.png", "plate.png"]
        .into_iter()
        .map(String::from)
        .chain((0..=KEPT_PICTURES).map(|index| format!("{index}.png")))
    {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    }
    assert!(app.state.pictures.contains_key("bobs-ring.png"));
    assert!(!app.state.pictures.contains_key("plate.png"));
}

#[test]
fn profile_effects_are_kept_a_few_at_a_time_and_their_pictures_go_with_the_card() {
    use icebreak_model::chat::{EffectLayer, ProfileEffect};
    let effect = |sku: &str| {
        Arc::new(ProfileEffect {
            sku: sku.into(),
            still: Some(format!("{sku}-still.png#effect")),
            layers: vec![EffectLayer {
                src: format!("{sku}-layer.png#effect"),
                x: 0,
                y: 0,
                start: 0,
                duration: 1000,
                looped: false,
                loop_delay: 0,
            }],
        })
    };
    let mut app = connected();
    // Effects play only once the profile switch lets them.
    app.dispatch(Action::SetCosmetics(Cosmetics {
        effects: true,
        ..Cosmetics::default()
    }));
    for sku in 0..10 {
        app.apply(Event::People(PeopleEvent::ProfileEffect(effect(
            &sku.to_string(),
        ))));
    }
    let kept: Vec<_> = app
        .state
        .profile_effects
        .iter()
        .map(|e| e.sku.as_str())
        .collect();
    assert_eq!(
        kept,
        ["2", "3", "4", "5", "6", "7", "8", "9"],
        "the last eight"
    );
    // The same one again replaces it rather than adding another.
    app.apply(Event::People(PeopleEvent::ProfileEffect(effect("5"))));
    assert_eq!(app.state.profile_effects.len(), 8);
    assert_eq!(app.state.profile_effects.last().unwrap().sku, "5");
    // Open on a profile naming effect 9, only its still picture is asked for.
    app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "1".into(),
            effect: Some("9".into()),
            theme: None,
            ..Default::default()
        },
        large: false,
        loading: false,
        kept: false,
        note: None,
        ..Default::default()
    }));
    app.dispatch(Action::CloseAside);
    assert!(app.requested_pictures.contains("9-still.png#effect"));
    assert!(!app.requested_pictures.contains("9-layer.png#effect"));
    // Its pictures stay as others arrive, even past the trim.
    for url in ["9-still.png#effect", "9-layer.png#effect"]
        .into_iter()
        .map(String::from)
        .chain((0..=KEPT_PICTURES).map(|index| format!("{index}.png")))
    {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    }
    for shown in ["9-still.png#effect", "9-layer.png#effect"] {
        assert!(app.state.pictures.contains_key(shown), "{shown} stays");
    }
    assert!(!app.state.pictures.contains_key("0.png"));
    // The card closing takes them, though the trim is far off, and opening it
    // again asks for them again.
    let changes = app.state.picture_changes;
    app.dispatch(Action::CloseProfile);
    for gone in ["9-still.png#effect", "9-layer.png#effect"] {
        assert!(!app.state.pictures.contains_key(gone), "{gone} goes");
        assert!(!app.requested_pictures.contains(gone), "{gone} goes");
    }
    assert!(
        app.state.picture_changes > changes,
        "the window lets go too"
    );
    assert!(app.effect_pictures.is_empty());
}

#[test]
fn a_cards_frame_and_both_banner_pictures_go_with_it() {
    let mut app = connected();
    let layer = "https://cdn.discordapp.com/media/v1/collectibles-shop/9/a/static";
    let banner = "https://cdn.discordapp.com/banners/1/a_77.png?size=600";
    let moving = "https://cdn.discordapp.com/banners/1/a_77.gif?size=600";
    app.state.profile = Some(Arc::new(ProfileView {
        profile: Profile {
            id: "1".into(),
            banner: Some(banner.into()),
            frame: Arc::from([icebreak_model::chat::ProfileFrameLayer {
                src: layer.into(),
                kind: "staple".into(),
                anchor: "top".into(),
                front: true,
            }]),
            theme: None,
            ..Default::default()
        },
        ..Default::default()
    }));
    for url in [layer, banner, moving].into_iter().map(String::from) {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    }
    // They stay while the card shows, and go as it closes, though the trim
    // is far off: each is about the card's size.
    app.dispatch(Action::CloseAside);
    for shown in [layer, banner, moving] {
        assert!(app.state.pictures.contains_key(shown), "{shown} stays");
    }
    app.dispatch(Action::CloseProfile);
    for gone in [layer, banner, moving] {
        assert!(!app.state.pictures.contains_key(gone), "{gone} goes");
        assert!(!app.requested_pictures.contains(gone), "{gone} goes");
    }
}
