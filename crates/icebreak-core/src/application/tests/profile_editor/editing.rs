use super::*;

#[test]
fn a_server_profile_is_edited_as_discords_per_server_profile_editor_does() {
    use MenuChoice::*;
    use icebreak_protocol::chat::{OwnProfile, PickedPicture, ProfilePicture};
    let mut app = discord_server();
    let choices = app.menu_choices("discord:10");
    let at = |choice| choices.iter().position(|known| *known == choice);
    assert!(
        at(HideMuted) < at(EditServerProfile) && at(EditServerProfile) < at(CopyLink),
        "anyone may, though she may not change her nickname"
    );
    assert_eq!(
        app.header_choices("discord:10"),
        [
            ServerBoost,
            ServerSettings,
            ServerNotifications,
            ServerPrivacy,
            EditServerProfile,
            HideMuted,
            LeaveServer,
            CopyId
        ],
        "as Discord's dropdown orders them"
    );

    // Opening it asks Discord for her profile there.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::EditServerProfile("discord:10:11".into()))).as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::OwnProfile { server }))]
            if server.as_deref() == Some("discord:10")
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.loading() && !editor.may_rename && !editor.nitro());
    assert_eq!(editor.server_name, "Test");
    let profile = OwnProfile {
        name: String::new(),
        pronouns: "she/her".into(),
        bio: String::new(),
        avatar: Some("server-avatar.png".into()),
        banner: None,
        accent: None,
        fallback: icebreak_model::chat::Profile {
            name: "Alice".into(),
            avatar: Some("alice.png".into()),
            ..Default::default()
        },
    };
    let pictures = |app: &mut Application| {
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::OwnProfile {
                server: Some("discord:10".into()),
                result: Ok(Box::new(profile.clone())),
            },
        ))
        .into_iter()
        .flat_map(|effect| match effect {
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) => urls,
            _ => vec![],
        })
        .collect::<Vec<_>>()
    };
    assert_eq!(
        pictures(&mut app),
        ["server-avatar.png", "alice.png"],
        "the server's avatar and the main profile's, through the picture cache"
    );
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(editor.pronouns, "she/her");
    assert!(editor.change().is_none());

    // Without Nitro, she changes her pronouns, not her bio or pictures.
    for (field, text) in [
        (ProfileText::Name, "Ally"),
        (ProfileText::Pronouns, "they/them "),
        (ProfileText::Bio, "Hi"),
    ] {
        app.dispatch(Action::Place(PlaceAction::WriteProfile {
            field,
            text: text.into(),
        }));
    }
    assert!(
        app.dispatch(Action::Place(PlaceAction::PickProfilePicture {
            kind: ProfilePicture::Avatar,
            path: "cat.png".into(),
        }))
        .is_empty()
    );
    let saved = |effects: Vec<Effect>| match effects.as_slice() {
        [Effect::Backend(Command::Account(AccountCommand::SaveProfile { server, change }))] => {
            assert_eq!(server.as_deref(), Some("discord:10"));
            change.clone()
        }
        other => panic!("{} effects", other.len()),
    };
    let change = saved(app.dispatch(Action::Place(PlaceAction::SaveProfile)));
    assert_eq!(change.pronouns.as_deref(), Some("they/them"));
    assert!(change.name.is_none() && change.bio.is_none() && change.avatar.is_none());
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty(),
        "once"
    );
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: Some("discord:10".into()),
            result: Err("Discord said no".into()),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(!editor.saving && editor.error.as_deref() == Some("Discord said no"));
    app.dispatch(Action::Place(PlaceAction::CloseProfileEditor));
    assert!(app.state.profile_editor.is_none());

    // With Nitro and Change Nickname, everything; a new avatar, then the
    // banner left to the main profile's.
    change_server(&mut app, |server| {
        use icebreak_discord_proto::ready::permission;
        let bits =
            permission::VIEW_CHANNEL | permission::SEND_MESSAGES | permission::CHANGE_NICKNAME;
        server.put_role(
            &serde_json::json!({"id": "10", "name": "@everyone", "position": 0,
                                            "permissions": bits.to_string()}),
        );
    });
    let mut snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    snapshot.account = Some(icebreak_discord_api::service::Account {
        username: String::new(),
        name: "Alice".into(),
        avatar: "alice.png".into(),
        decoration: None,
        nameplate: None,
        premium_type: 2,
        mfa_enabled: false,
        has_email: true,
        nsfw_allowed: false,
        nsfw_commands_in_dms: false,
    });
    app.apply(discord_event(snapshot));
    app.dispatch(Action::Place(PlaceAction::EditServerProfile(
        "discord:10".into(),
    )));
    pictures(&mut app);
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.may_rename && editor.nitro() && !editor.upgrade());
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Name,
        text: "Ally".into(),
    }));
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Bio,
        text: "x".repeat(BIO_LIMIT + 1),
    }));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(editor.too_long(), Some(ProfileText::Bio));
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty(),
        "too long"
    );
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Bio,
        text: "Here for #general.".into(),
    }));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::PickProfilePicture {
            kind: ProfilePicture::Avatar,
            path: "cat.png".into(),
        }))
        .as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::ProfilePicture {
                kind: ProfilePicture::Avatar,
                ..
            }
        ))]
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty(),
        "while it reads"
    );
    let picked = PickedPicture {
        mime: "image/png",
        data: Arc::from(&b"png"[..]),
        preview: Arc::default(),
    };
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfilePicture {
            kind: ProfilePicture::Avatar,
            path: "cat.png".into(),
            result: Ok(picked),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.picture(ProfilePicture::Avatar).1.is_some());
    assert!(editor.resettable(ProfilePicture::Avatar));
    assert!(
        !editor.resettable(ProfilePicture::Banner),
        "it has none of its own"
    );
    app.dispatch(Action::Place(PlaceAction::ResetProfilePicture(
        ProfilePicture::Banner,
    )));
    let change = saved(app.dispatch(Action::Place(PlaceAction::SaveProfile)));
    assert_eq!(change.name.as_deref(), Some("Ally"));
    assert_eq!(change.bio.as_deref(), Some("Here for #general."));
    assert!(matches!(&change.avatar, Some(Some(picked)) if &*picked.data == b"png"));
    assert!(change.banner.is_none(), "nothing to reset");
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: Some("discord:10".into()),
            result: Ok(()),
        },
    ));
    assert!(
        app.state
            .profile_editor
            .as_ref()
            .unwrap()
            .change()
            .is_none(),
        "it stays open with nothing left to save"
    );

    // Resetting the server avatar sends none, so the main one shows.
    app.dispatch(Action::Place(PlaceAction::EditServerProfile(
        "discord:10".into(),
    )));
    pictures(&mut app);
    app.dispatch(Action::Place(PlaceAction::ResetProfilePicture(
        ProfilePicture::Avatar,
    )));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(editor.picture(ProfilePicture::Avatar), (None, None));
    let change = saved(app.dispatch(Action::Place(PlaceAction::SaveProfile)));
    assert!(matches!(change.avatar, Some(None)));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::UnlockNitro)).as_slice(),
        [Effect::OpenPage(page)] if page == "https://discord.com/nitro"
    ));
}

#[test]
fn the_main_profile_is_edited_as_discords_profile_editor_does() {
    use icebreak_protocol::chat::{OwnProfile, PickedPicture, ProfilePicture};
    let mut app = new_application();
    assert!(
        app.dispatch(Action::Place(PlaceAction::EditProfile))
            .is_empty(),
        "not without Discord"
    );
    let mut app = discord_server();
    // The account's own profile comes too, for its theme and name style,
    // when the account is known.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::EditProfile))
            .as_slice(),
        [
            Effect::Backend(Command::Account(AccountCommand::OwnProfile {
                server: None
            })),
            ..
        ]
    ));
    let profile = OwnProfile {
        name: "Alice".into(),
        bio: "Hi".into(),
        avatar: Some("alice.png".into()),
        accent: Some(0xff0000),
        fallback: icebreak_model::chat::Profile {
            name: "alice".into(),
            avatar: Some("default.png".into()),
            ..Default::default()
        },
        ..Default::default()
    };
    let load = |app: &mut Application| {
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::OwnProfile {
                server: None,
                result: Ok(Box::new(profile.clone())),
            },
        ));
    };
    // A server's answer doesn't fill it.
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: Some("discord:10".into()),
            result: Ok(Box::new(OwnProfile::default())),
        },
    ));
    assert!(app.state.profile_editor.as_ref().unwrap().loading());
    load(&mut app);
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(
        (editor.name.as_str(), editor.colour.as_str()),
        ("Alice", "#ff0000")
    );
    // Without Nitro: everything but the banner, which the colour stands in for.
    assert!(editor.may_write(ProfileText::Name) && editor.may_write(ProfileText::Bio));
    assert!(editor.may_write(ProfileText::Colour));
    assert!(
        editor.may_picture(ProfilePicture::Avatar) && !editor.may_picture(ProfilePicture::Banner)
    );
    assert!(editor.change().is_none());

    let write = |app: &mut Application, field, text: &str| {
        app.dispatch(Action::Place(PlaceAction::WriteProfile {
            field,
            text: text.into(),
        }));
    };
    write(&mut app, ProfileText::Name, "Ally");
    write(&mut app, ProfileText::Bio, "Hello");
    write(&mut app, ProfileText::Colour, "teal");
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty(),
        "not a colour"
    );
    write(&mut app, ProfileText::Colour, "#00f");
    // The bar's Reset puts back what Discord has.
    app.dispatch(Action::Place(PlaceAction::UndoProfileEdits));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!((editor.name.as_str(), editor.bio.as_str()), ("Alice", "Hi"));
    assert_eq!(editor.colour, "#ff0000");
    assert!(editor.change().is_none());
    write(&mut app, ProfileText::Name, "Ally");
    write(&mut app, ProfileText::Bio, "Hello");
    write(&mut app, ProfileText::Colour, "#00f");
    assert!(
        app.dispatch(Action::Place(PlaceAction::PickProfilePicture {
            kind: ProfilePicture::Banner,
            path: "sky.png".into(),
        }))
        .is_empty(),
        "a banner takes Nitro"
    );
    let gif = PickedPicture {
        mime: "image/gif",
        data: Arc::from(&b"gif"[..]),
        preview: Arc::default(),
    };
    let read = |app: &mut Application, picked: &PickedPicture| {
        assert_eq!(
            app.dispatch(Action::Place(PlaceAction::PickProfilePicture {
                kind: ProfilePicture::Avatar,
                path: "cat.gif".into(),
            }))
            .len(),
            1
        );
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::ProfilePicture {
                kind: ProfilePicture::Avatar,
                path: "cat.gif".into(),
                result: Ok(picked.clone()),
            },
        ));
    };
    read(&mut app, &gif);
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(
        editor.error.as_deref(),
        Some("An animated avatar takes Nitro.")
    );
    assert_eq!(editor.picture(ProfilePicture::Avatar).0, Some("alice.png"));
    // Remove Avatar goes back to Discord's default.
    app.dispatch(Action::Place(PlaceAction::ResetProfilePicture(
        ProfilePicture::Avatar,
    )));
    let saved = |effects: Vec<Effect>| match effects.as_slice() {
        [
            Effect::Backend(Command::Account(AccountCommand::SaveProfile {
                server: None,
                change,
            })),
        ] => change.clone(),
        other => panic!("{} effects", other.len()),
    };
    let change = saved(app.dispatch(Action::Place(PlaceAction::SaveProfile)));
    assert_eq!(change.name.as_deref(), Some("Ally"));
    assert_eq!(change.bio.as_deref(), Some("Hello"));
    assert_eq!(change.accent, Some(Some(0x0000ff)));
    assert!(matches!(change.avatar, Some(None)));
    assert!(change.pronouns.is_none() && change.banner.is_none());
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: None,
            result: Ok(()),
        },
    ));
    assert!(
        app.state
            .profile_editor
            .as_ref()
            .unwrap()
            .change()
            .is_none()
    );

    // With Nitro: a banner and an animated avatar, and no banner colour,
    // which Discord shows only without.
    let mut snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    snapshot.account = Some(icebreak_discord_api::service::Account {
        username: String::new(),
        name: "Alice".into(),
        avatar: "alice.png".into(),
        decoration: None,
        nameplate: None,
        premium_type: 2,
        mfa_enabled: false,
        has_email: true,
        nsfw_allowed: false,
        nsfw_commands_in_dms: false,
    });
    app.apply(discord_event(snapshot));
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    load(&mut app);
    write(&mut app, ProfileText::Colour, "");
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.may_picture(ProfilePicture::Banner) && !editor.may_write(ProfileText::Colour));
    assert!(editor.change().is_none(), "the colour isn't sent");
    read(&mut app, &gif);
    let change = saved(app.dispatch(Action::Place(PlaceAction::SaveProfile)));
    assert!(matches!(&change.avatar, Some(Some(picked)) if picked.mime == "image/gif"));
    assert!(change.accent.is_none());
}
