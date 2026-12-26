use super::*;
use icebreak_model::chat::Presence;

#[test]
fn a_linked_discord_profile_loads_for_someone_not_listed() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::Open("discord:10:11".into()));

    let effects = app.dispatch(Action::ShowProfile {
        user: "4242".into(),
        large: true,
    });
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::People(PeopleCommand::Profile { room, user, .. }))
                if room == "discord:10:11" && user == "4242"
        )),
        "Discord's profile is fetched"
    );
    let view = app.state.profile.as_ref().unwrap();
    assert!(view.large && view.loading);
    assert_eq!(view.profile.id, "4242");
    assert_eq!(view.profile.name, "4242", "the id stands in while it loads");

    app.apply(Event::People(PeopleEvent::Profile {
        user: "4242".into(),
        result: Ok(Box::new(Profile {
            id: "4242".into(),
            name: "Nia".into(),
            handle: "nia".into(),
            ..Default::default()
        })),
    }));
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.loading);
    assert_eq!(view.profile.name, "Nia");
    assert_eq!(view.profile.handle, "nia");
}

/// A message's sender carries the network's prefix, which Discord knows
/// nobody by.
#[test]
fn a_message_senders_profile_is_asked_for_by_their_own_id() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::Open("discord:10:11".into()));
    let effects = app.dispatch(Action::ShowProfile {
        user: "discord:4242".into(),
        large: false,
    });
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::People(PeopleCommand::Profile { user, .. })) if user == "4242"
    )));
    assert_eq!(app.state.profile.as_ref().unwrap().profile.id, "4242");
}

/// Someone whose card opens off the member list's loaded rows gets their
/// status from the presence Discord answers for the profile's server.
#[test]
fn a_profiles_presence_comes_from_its_server() {
    let mut app = discord_server();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::Open("discord:10:11".into()));
    app.dispatch(Action::ShowProfile {
        user: "4242".into(),
        large: false,
    });
    assert_eq!(app.state.profile.as_ref().unwrap().profile.presence, None);
    app.apply(Event::People(PeopleEvent::ProfilePresence {
        user: "4242".into(),
        presence: Presence::Idle,
        activity: Some("brb".into()),
        activities: Default::default(),
    }));
    let profile = &app.state.profile.as_ref().unwrap().profile;
    assert_eq!(profile.presence, Some(Presence::Idle));
    assert_eq!(profile.activity.as_deref(), Some("brb"));
    app.apply(Event::People(PeopleEvent::ProfilePresence {
        user: "1".into(),
        presence: Presence::Online,
        activity: None,
        activities: Default::default(),
    }));
    assert_eq!(
        app.state.profile.as_ref().unwrap().profile.presence,
        Some(Presence::Idle),
        "someone else's goes nowhere"
    );
}

#[test]
fn matrix_profiles_show_what_the_member_list_knows() {
    let mut app = connected();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    app.dispatch(Action::SelectRoom("general".into()));
    app.apply(Event::People(PeopleEvent::Members {
        room: "general".into(),
        members: Ok(vec![ChatMember {
            bot: false,
            id: "@bob:test".into(),
            name: "Bob".into(),
            username: None,
            role: Role::Moderator,
            avatar: Some("bob.png".into()),
            decoration: None,
            nameplate: None,
            style: None,
            group: None,
            presence: None,
            color: None,
            activity: None,
            activities: Default::default(),
            roles: Default::default(),
            timed_out_until: None,
            tag: None,
            group_icon: None,
            role_icon: None,
            boosting_since: None,
            color_end: None,
        }]),
    }));
    let effects = app.dispatch(Action::ShowProfile {
        user: "@bob:test".into(),
        large: false,
    });
    assert!(
        !effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::People(PeopleCommand::Profile { .. }))
        )),
        "Matrix has nothing more to fetch"
    );
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.large && !view.loading);
    assert_eq!(view.profile.handle, "@bob:test");
    assert_eq!(view.profile.roles[0].name, "Moderator");
    app.dispatch(Action::EnlargeProfile);
    assert!(app.state.profile.as_ref().unwrap().large);
    app.dispatch(Action::SelectRoom("games".into()));
    assert!(app.state.profile.is_none(), "another room closes it");

    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    app.dispatch(Action::ShowDmProfile("dm".into()));
    let view = app.state.profile.as_ref().unwrap();
    assert!(view.large, "a DM's profile opens full size");
    assert_eq!(view.profile.name, "DM");
    app.dispatch(Action::CloseProfile);
    assert!(app.state.profile.is_none());
    app.dispatch(Action::ShowDmProfile("general".into()));
    assert!(app.state.profile.is_none(), "a room has no one person");
}

#[test]
fn decorations_and_nameplates_reach_profiles_and_the_account() {
    use icebreak_discord_api::service::{Account, Conversation, Snapshot, Status};
    use icebreak_discord_proto::collectibles::{Nameplate, Style};
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        conversations: vec![Arc::new(Conversation {
            id: "30".into(),
            name: "Ann".into(),
            decoration: Some("ring.png".into()),
            style: Style::parse(&serde_json::json!(
                {"font_id": 4, "effect_id": 3, "colors": [65280]}
            )),
            person: Some("7".into()),
            people: 2,
            ..Default::default()
        })],
        account: Some(Account {
            username: String::new(),
            name: "Me".into(),
            avatar: "me.png".into(),
            decoration: Some("mine.png".into()),
            nameplate: Some(Nameplate {
                picture: "plate.png".into(),
                colors: Some([0x730bc8, 0x972fed]),
            }),
            premium_type: 0,
            mfa_enabled: false,
            has_email: true,
            nsfw_allowed: false,
            nsfw_commands_in_dms: false,
        }),
        ..Default::default()
    }));
    // The DM's card shows their decoration before Discord's profile
    // arrives.
    app.dispatch(Action::ShowDmProfile("discord:@me:30".into()));
    let view = app.state.profile.as_ref().unwrap();
    assert_eq!(view.profile.decoration.as_deref(), Some("ring.png"));
    let style = view.profile.style.as_ref().unwrap();
    assert_eq!(
        (style.font, style.effect, style.colors()),
        (4, 3, &[0x00ff00][..])
    );
    // Without Matrix the account is Discord's, and its card has both.
    if !icebreak_app_state::signs_in(Network::Matrix) {
        assert_eq!(app.state.discord().decoration.as_deref(), Some("mine.png"));
        let plate = app.state.discord().nameplate.as_ref().unwrap();
        assert_eq!(
            (&*plate.picture, plate.colors),
            ("plate.png", Some([0x730bc8, 0x972fed]))
        );
    }
}

#[test]
fn profile_switches_that_are_off_ask_for_nothing() {
    use icebreak_discord_api::service::{Account, Conversation, Snapshot, Status};
    use icebreak_discord_proto::collectibles::Nameplate;
    let open = |cosmetics: Cosmetics| {
        let mut app = new_application();
        app.dispatch(Action::SetCosmetics(cosmetics));
        // Nameplates have their own switch, which follows decorations here.
        app.dispatch(Action::HideNameplates(!cosmetics.decorations));
        app.apply(discord_event(Snapshot {
            status: Status::Online,
            conversations: vec![Arc::new(Conversation {
                id: "30".into(),
                name: "Ann".into(),
                decoration: Some("ring.png".into()),
                person: Some("7".into()),
                people: 2,
                ..Default::default()
            })],
            account: Some(Account {
                username: String::new(),
                name: "Me".into(),
                avatar: "me.png".into(),
                decoration: Some("mine.png".into()),
                nameplate: Some(Nameplate {
                    picture: "plate.png".into(),
                    colors: Some([0x730bc8, 0x730bc8]),
                }),
                premium_type: 0,
                mfa_enabled: false,
                has_email: true,
                nsfw_allowed: false,
                nsfw_commands_in_dms: false,
            }),
            ..Default::default()
        }));
        let effects = app.dispatch(Action::ShowDmProfile("discord:@me:30".into()));
        let effect = effects.iter().find_map(|effect| match effect {
            Effect::Backend(Command::People(PeopleCommand::Profile {
                effect,
                frame,
                badges,
                ..
            })) => Some((*effect, *frame, *badges)),
            _ => None,
        });
        (app, effect)
    };
    let off = Cosmetics {
        effects: false,
        decorations: false,
        moving: false,
        name_styles: false,
        name_colours: false,
        server_tags: false,
        badges: false,
        frames: false,
        background: false,
    };
    let (app, effect) = open(off);
    assert_eq!(
        effect,
        Some((false, false, false)),
        "neither the effect, the frame nor the badge levels are asked about"
    );
    for url in ["ring.png", "mine.png", "plate.png"] {
        assert!(!app.requested_pictures.contains(url), "{url} isn't fetched");
    }
    // A background that's off asks for no banner, and on asks for it.
    let banner = |cosmetics: Cosmetics| {
        let (mut app, _) = open(cosmetics);
        app.apply(Event::People(PeopleEvent::Profile {
            user: "7".into(),
            result: Ok(Box::new(Profile {
                id: "7".into(),
                banner: Some("ann-banner.png".into()),
                ..Default::default()
            })),
        }));
        app.requested_pictures.contains("ann-banner.png")
    };
    assert!(!banner(off), "a background that's off isn't asked about");
    assert!(banner(Cosmetics::default()), "the banner is asked about");
    // By default everything shows, as the stack draws it.
    let (app, effect) = open(Cosmetics::default());
    assert_eq!(
        effect,
        Some((true, true, true)),
        "the effect, the frame and the badge levels are asked about"
    );
    assert!(app.requested_pictures.contains("ring.png"));
    if !icebreak_app_state::signs_in(Network::Matrix) {
        assert!(app.requested_pictures.contains("mine.png"));
        assert!(app.requested_pictures.contains("plate.png"));
    }
    // Effects alone off asks for no effect, and still for decorations.
    let (app, effect) = open(Cosmetics {
        effects: false,
        ..Cosmetics::default()
    });
    assert_eq!(
        effect,
        Some((false, true, true)),
        "an effect that may not play isn't asked about"
    );
    assert!(app.requested_pictures.contains("ring.png"));
}

#[test]
fn discord_profiles_load_the_rest_from_discord() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        conversations: vec![Arc::new(Conversation {
            id: "30".into(),
            name: "Ann".into(),
            avatar: Some("ann.png".into()),
            person: Some("7".into()),
            people: 2,
            ..Default::default()
        })],
        ..Default::default()
    }));
    let effects = app.dispatch(Action::ShowDmProfile("discord:@me:30".into()));
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::People(PeopleCommand::Profile { room, user, .. })) if room == "discord:@me:30" && user == "7"
        )),
        "Discord's profile is fetched"
    );
    let view = app.state.profile.as_ref().unwrap();
    assert!(view.loading && view.profile.handle.is_empty());
    assert_eq!(view.profile.avatar.as_deref(), Some("ann.png"));

    app.apply(Event::People(PeopleEvent::Profile {
        user: "8".into(),
        result: Err("gone".into()),
    }));
    assert!(
        app.state.profile.as_ref().unwrap().loading,
        "another person's answer is stale"
    );
    let effects = app.apply(Event::People(PeopleEvent::Profile {
        user: "7".into(),
        result: Ok(Box::new(Profile {
            id: "7".into(),
            name: "Ann".into(),
            handle: "ann".into(),
            banner: Some("ann-banner.png".into()),
            bio: "Hi".into(),
            ..Default::default()
        })),
    }));
    assert!(
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) if urls.iter().any(|url| url == "ann-banner.png")
        )),
        "the banner downloads"
    );
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.loading && view.note.is_none());
    assert_eq!(
        (view.profile.handle.as_str(), view.profile.bio.as_str()),
        ("ann", "Hi")
    );

    app.dispatch(Action::ShowDmProfile("discord:@me:30".into()));
    app.apply(Event::People(PeopleEvent::Profile {
        user: "7".into(),
        result: Err("Missing Access".into()),
    }));
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.loading && view.note.is_some());
}
