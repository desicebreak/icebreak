use super::*;
use icebreak_model::chat::{Nameplate, ServerTag};

#[test]
fn closing_a_card_forgets_a_pending_banner_but_keeps_the_accounts() {
    let mut app = connected();
    let banner = "https://cdn.discordapp.com/banners/1/hash.png?size=600";
    let profile = Profile {
        banner: Some(banner.into()),
        ..Default::default()
    };
    let card = Arc::new(ProfileView {
        profile: profile.clone(),
        ..Default::default()
    });
    let arrival = || {
        Event::Media(MediaEvent::Picture {
            url: banner.into(),
            picture: Arc::new(Picture::default()),
        })
    };
    app.state.profile = Some(card.clone());
    app.request_pictures();
    assert!(app.picture_requested(banner));
    app.dispatch(Action::CloseProfile);
    app.apply(arrival());
    assert!(!app.state.pictures.contains_key(banner));

    app.state.discord_mut().profile = Some(Arc::new(profile));
    app.state.profile = Some(card);
    app.request_pictures();
    app.apply(arrival());
    app.dispatch(Action::CloseProfile);
    assert!(app.state.pictures.contains_key(banner));
}

#[test]
fn the_selected_dms_nameplate_stays_and_the_others_go() {
    let mut app = connected();
    let selected = app.state.selected.clone().unwrap();
    let plate = |picture: &str| {
        Some(Arc::new(Nameplate {
            picture: picture.into(),
            colors: None,
        }))
    };
    let dm = |id: &str, picture: &str| {
        let room = app.state.rooms[0].clone();
        Arc::new(ChatRoom {
            id: id.into(),
            nameplate: plate(picture),
            ..(*room).clone()
        })
    };
    let rooms = vec![dm(&selected, "shown.png"), dm("other", "other.png")];
    app.state.rooms = rooms;
    for url in ["shown.png", "other.png"]
        .into_iter()
        .map(String::from)
        .chain((0..KEPT_PICTURES).map(|index| format!("{index}.png")))
    {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    }
    assert!(app.state.pictures.contains_key("shown.png"));
    assert!(!app.state.pictures.contains_key("other.png"));
}

#[test]
fn server_tag_badges_on_screen_stay_with_the_avatars() {
    let mut app = connected();
    let badge = "https://cdn.discordapp.com/clan-badges/10/abc.png?size=32";
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![ChatMessage {
            tag: Some(ServerTag {
                text: "CODE".into(),
                badge: Some(badge.into()),
                guild: std::num::NonZeroU64::new(10),
            }),
            ..message("e:$ann", false)
        }]),
    }));
    for url in std::iter::once(badge.to_owned()).chain((0..KEPT_PICTURES).map(|i| i.to_string())) {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    }
    assert!(app.state.pictures.contains_key(badge));
    assert_eq!(app.state.pictures.len(), 1, "the rest went");
}

#[test]
fn avatars_stay_only_near_the_rows_on_screen() {
    let mut app = connected();
    // A busy channel followed for a while: each message someone else's.
    let messages: Vec<_> = (0..300)
        .map(|index| ChatMessage {
            avatar: Some(format!("{index}.png")),
            ..message(&format!("e:${index}"), false)
        })
        .collect();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(messages),
    }));
    app.dispatch(Action::Overlay(OverlayAction::VisibleMessages {
        room: "dm".into(),
        items: (280..290).map(|index| format!("e:${index}")).collect(),
        at_end: false,
    }));
    for index in 0..=KEPT_PICTURES {
        app.requested_pictures.insert(format!("{index}.png"));
        app.apply(Event::Media(MediaEvent::Picture {
            url: format!("{index}.png"),
            picture: Arc::new(Picture::default()),
        }));
    }
    let kept = |index: usize| app.state.pictures.contains_key(&format!("{index}.png"));
    assert!(kept(280) && kept(289), "those on screen stay");
    assert!(kept(250) && kept(299), "as do those a short scroll away");
    assert!(!kept(249) && !kept(0), "the rest of the timeline's go");
    assert_eq!(app.state.pictures.len(), 50);
}

#[test]
fn custom_emoji_kept_do_not_let_other_pictures_pile_up() {
    let mut app = connected();
    let mut arrive = |url: String| {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    };
    // A few servers' emoji, as the picker asks for them.
    for index in 0..2 * KEPT_PICTURES {
        arrive(format!("https://cdn.discordapp.com/emojis/{index}.png"));
    }
    for index in 0..=KEPT_PICTURES {
        arrive(format!("{index}.png"));
    }
    assert_eq!(
        app.state.pictures.len(),
        2 * KEPT_PICTURES,
        "only the emoji stay"
    );
}

#[test]
fn a_closed_picker_lets_go_of_every_emoji_but_those_on_screen() {
    let mut app = connected();
    let shown = "https://cdn.discordapp.com/emojis/1.png".to_owned();
    let mut message = ChatMessage {
        item: "m1".into(),
        ..Default::default()
    };
    message.emoji.push(icebreak_core_emoji(&shown));
    app.state.messages = Arc::new(vec![Arc::new(message)]);
    let arrive = |app: &mut Application, url: String| {
        app.requested_pictures.insert(url.clone());
        app.apply(Event::Media(MediaEvent::Picture {
            url,
            picture: Arc::new(Picture::default()),
        }));
    };
    arrive(&mut app, shown.clone());
    // A handful, far fewer than a large account has.
    for index in 2..12 {
        arrive(
            &mut app,
            format!("https://cdn.discordapp.com/emojis/{index}.png"),
        );
    }
    arrive(&mut app, "avatar.png".into());
    app.dispatch(Action::UnloadEmojiPictures);
    let mut kept: Vec<&str> = app.state.pictures.keys().map(String::as_str).collect();
    kept.sort_unstable();
    assert_eq!(kept, ["avatar.png", shown.as_str()]);
    // The next look asks for those it let go of again.
    assert!(
        !app.requested_pictures
            .contains("https://cdn.discordapp.com/emojis/2.png")
    );
    assert!(app.requested_pictures.contains(&shown));
}

#[test]
fn emoji_the_picker_let_go_of_are_called_off_and_not_kept_if_they_come() {
    let mut app = connected();
    let near = "https://cdn.discordapp.com/emojis/1.png".to_owned();
    let far = "https://cdn.discordapp.com/emojis/2.png".to_owned();
    let asked = app.dispatch(Action::LoadPicturesFirst(vec![near.clone(), far.clone()]));
    assert_eq!(asked.len(), 1);
    // The picker scrolled on: the far one, not come yet, is called off.
    let effects = app.dispatch(Action::KeepEmojiPictures(vec![near.clone()]));
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Media(MediaCommand::CancelPictures(urls)))]
            if *urls == [far.clone()]
    ));
    // It comes all the same, and isn't kept; the near one is.
    for url in [&far, &near] {
        app.apply(Event::Media(MediaEvent::Picture {
            url: url.clone(),
            picture: Arc::new(Picture::default()),
        }));
    }
    assert!(!app.state.pictures.contains_key(&far));
    assert!(app.state.pictures.contains_key(&near));
    // Asked for again, it is kept when it comes.
    app.dispatch(Action::LoadPicturesFirst(vec![far.clone()]));
    app.apply(Event::Media(MediaEvent::Picture {
        url: far.clone(),
        picture: Arc::new(Picture::default()),
    }));
    assert!(app.state.pictures.contains_key(&far));
}

#[test]
fn animation_pins_cover_viewport_emoji_not_every_loaded_message() {
    let mut app = connected();
    app.state.messages = Arc::new(
        (0..100)
            .map(|index| {
                Arc::new(ChatMessage {
                    item: format!("m{index}"),
                    emoji: vec![icebreak_core_emoji(&format!("emoji-{index}.gif"))],
                    ..Default::default()
                })
            })
            .collect(),
    );
    assert_eq!(
        app.visible_message_emoji().count(),
        0,
        "no viewport has been reported yet"
    );
    app.visible_messages = vec!["m40".into(), "m42".into()];
    let pictures: Vec<&str> = app
        .visible_message_emoji()
        .map(|emoji| emoji.picture.as_str())
        .collect();
    assert_eq!(pictures, ["emoji-40.gif", "emoji-41.gif", "emoji-42.gif"]);
    app.visible_messages = vec!["m90".into()];
    assert_eq!(app.visible_message_emoji().count(), 1);
    app.visible_messages.clear();
    assert_eq!(app.visible_message_emoji().count(), 0);

    // Reply quotes in view also keep their custom emoji pinned.
    app.state.messages = Arc::new(vec![Arc::new(ChatMessage {
        item: "reply-row".into(),
        reply: Some(icebreak_model::chat::Reply {
            author: "desu".into(),
            body: ":AMkiss:".into(),
            emoji: vec![icebreak_core_emoji("reply-emoji.png")],
            ..Default::default()
        }),
        ..Default::default()
    })]);
    app.visible_messages = vec!["reply-row".into()];
    let reply_pictures: Vec<&str> = app
        .visible_message_emoji()
        .map(|emoji| emoji.picture.as_str())
        .collect();
    assert_eq!(reply_pictures, ["reply-emoji.png"]);
}

/// A Discord picture a plugin's drawing names (an avatar in the row Call
/// Timer keeps over the account) stays while the drawing is up: before, it
/// was let go with the avatars nothing on screen named, and the row fell back
/// to its letter until the drawing changed.
#[cfg(feature = "plugins")]
#[test]
fn pictures_a_plugin_draws_stay_when_many_have_arrived() {
    use icebreak_plugins_ui::slots::{Slot, Slots};
    use icebreak_plugins_ui::ui::{PluginName, Tree};
    let mut app = connected();
    let avatar = "https://cdn.discordapp.com/avatars/5/a.png?size=64";
    let mut slots = Slots::new(vec![PluginName {
        id: "com.example.timer".into(),
        name: "Timer".into(),
    }]);
    let tree = Tree::parse(&format!(
        r#"{{"rows":[{{"cells":[{{"kind":"image","src":"{avatar}","width":20,"height":20}}]}}]}}"#
    ))
    .expect("a tree");
    assert!(slots.set("com.example.timer", Slot::AccountPanel, tree));
    app.state.plugin_slots = Some(Box::new(slots));
    app.requested_pictures.insert(avatar.into());
    app.apply(Event::Media(MediaEvent::Picture {
        url: avatar.into(),
        picture: Arc::new(Picture::default()),
    }));
    for index in 0..KEPT_PICTURES + 5 {
        app.requested_pictures.insert(format!("{index}.png"));
        app.apply(Event::Media(MediaEvent::Picture {
            url: format!("{index}.png"),
            picture: Arc::new(Picture::default()),
        }));
    }
    assert!(
        app.state.pictures.contains_key(avatar),
        "the avatar a plugin draws is kept"
    );
    assert!(app.requested_pictures.contains(avatar));
    assert!(
        app.state.pictures.len() < KEPT_PICTURES,
        "the rest still went"
    );
}
