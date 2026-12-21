use super::*;

#[test]
#[cfg(feature = "discord")]
fn a_chosen_server_tag_saves_and_the_account_profile_is_fetched_again() {
    use icebreak_protocol::chat::OwnProfile;
    let mut app = discord_server();
    app.state.discord_mut().user = Some("1".into());
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(OwnProfile::default())),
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

    let saved = |effects: Vec<Effect>| match effects.as_slice() {
        [
            Effect::Backend(Command::Account(AccountCommand::SaveProfile {
                server: None,
                change,
            })),
        ] => change.primary_server.clone(),
        other => panic!("{} effects", other.len()),
    };
    app.dispatch(Action::ChooseServerTag("9".into()));
    assert_eq!(
        saved(app.dispatch(Action::Place(PlaceAction::SaveProfile))),
        Some(Some("9".into()))
    );
    let effects = app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: None,
            result: Ok(()),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.change().is_none(), "it stays open, saved");
    assert_eq!(
        editor.chosen_tag,
        Some(Some("9".into())),
        "the tag stays shown"
    );
    let profile = editor.profile.clone().unwrap();
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile)),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(!editor.refreshing);
    assert!(
        editor.change().is_none(),
        "the saved tag is no longer a change"
    );
    assert!(
        matches!(
            effects.as_slice(),
            [Effect::Backend(Command::Account(
                AccountCommand::OwnProfile { server: None }
            ))]
        ),
        "the profile is read back once, and its answer fills the card too"
    );
    assert!(
        app.dispatch(Action::LoadOwnProfile)
            .iter()
            .any(|effect| matches!(
                effect,
                Effect::Backend(Command::People(PeopleCommand::Profile { user, .. })) if user == "1"
            )),
        "what the popout shows comes fresh as it opens"
    );

    // An empty id takes the tag off; a refusal stays on screen.
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(OwnProfile::default())),
        },
    ));
    app.dispatch(Action::ChooseServerTag(String::new()));
    assert_eq!(
        saved(app.dispatch(Action::Place(PlaceAction::SaveProfile))),
        Some(None)
    );
    let effects = app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: None,
            result: Err("no".into()),
        },
    ));
    // Requests before the one refused went through, so what Discord has is
    // asked for again, once; the popout asks as it next opens.
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::OwnProfile { server: None }
        ))]
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(editor.error.as_deref(), Some("no"));
    assert!(!editor.saving);
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(OwnProfile::default())),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(editor.error.as_deref(), Some("no"), "the refusal stays");
    assert_eq!(
        editor.change().and_then(|change| change.primary_server),
        Some(None),
        "what was refused is still a change"
    );
}

#[test]
#[cfg(feature = "discord")]
fn what_is_written_while_a_save_is_read_back_stays() {
    use icebreak_protocol::chat::OwnProfile;
    let mut app = discord_server();
    app.state.discord_mut().user = Some("1".into());
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    let profile = |name: &str, bio: &str| OwnProfile {
        name: name.into(),
        bio: bio.into(),
        ..Default::default()
    };
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile("Ann", "old"))),
        },
    ));
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Name,
        text: "Annie".into(),
    }));
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Bio,
        text: "new".into(),
    }));
    app.dispatch(Action::Place(PlaceAction::SaveProfile));
    // Typed while the save is on its way, and while it's read back.
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Bio,
        text: "newer".into(),
    }));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: None,
            result: Ok(()),
        },
    ));
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Pronouns,
        text: "she/her".into(),
    }));
    // Discord's answer, with what it now has and a name it changed.
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile("Annie!", "new"))),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(!editor.refreshing);
    assert_eq!(
        editor.name, "Annie!",
        "what wasn't touched since comes from Discord"
    );
    assert_eq!(editor.bio, "newer");
    assert_eq!(editor.pronouns, "she/her");
    let change = editor.change().expect("the later edits are still to save");
    assert_eq!(change.name, None);
    assert_eq!(change.bio.as_deref(), Some("newer"));
    assert_eq!(change.pronouns.as_deref(), Some("she/her"));
}

#[test]
#[cfg(feature = "discord")]
fn a_save_that_fails_part_way_keeps_what_was_written_and_reads_back_the_rest() {
    use icebreak_protocol::chat::OwnProfile;
    let mut app = discord_server();
    app.state.discord_mut().user = Some("1".into());
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(OwnProfile {
                name: "Ann".into(),
                ..Default::default()
            })),
        },
    ));
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Name,
        text: "Annie".into(),
    }));
    app.dispatch(Action::Place(PlaceAction::WriteProfile {
        field: ProfileText::Bio,
        text: "hi".into(),
    }));
    app.dispatch(Action::Place(PlaceAction::SaveProfile));
    // The name went through; the bio was refused.
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: None,
            result: Err("too long".into()),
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
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(OwnProfile {
                name: "Annie".into(),
                ..Default::default()
            })),
        },
    ));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!((editor.name.as_str(), editor.bio.as_str()), ("Annie", "hi"));
    assert_eq!(editor.error.as_deref(), Some("too long"));
    let change = editor.change().expect("the bio is still to save");
    assert_eq!(change.name, None, "the name Discord took is no change");
    assert_eq!(change.bio.as_deref(), Some("hi"));
}

/// The editor names its board's games once, from the profile it reads, as
/// the full profile does; the look comes with that profile too.
#[cfg(feature = "discord")]
#[test]
fn the_profile_editor_names_its_boards_games_once() {
    use icebreak_protocol::chat::OwnProfile;
    let mut app = discord_server();
    app.state.discord_mut().user = Some("1".into());
    let opened = app.dispatch(Action::Place(PlaceAction::EditProfile));
    assert!(
        matches!(
            opened.as_slice(),
            [Effect::Backend(Command::Account(
                AccountCommand::OwnProfile { server: None }
            ))]
        ),
        "the profile is asked for once"
    );
    let widgets = vec![icebreak_model::chat::ProfileWidget {
        title: "Want to Play".into(),
        lists_games: true,
        games: vec![icebreak_model::chat::ProfileGame {
            id: "7".into(),
            name: "Unknown game".into(),
            ..Default::default()
        }],
        ..Default::default()
    }];
    let profile = OwnProfile {
        fallback: Profile {
            id: "1".into(),
            theme: Some([0x11_22_33, 0x44_55_66]),
            widgets: widgets.clone(),
            ..Default::default()
        },
        ..Default::default()
    };
    let effects = app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile.clone())),
        },
    ));
    let asked = |effects: &[Effect]| {
        effects
            .iter()
            .filter(|effect| {
                matches!(
                    effect,
                    Effect::Backend(Command::People(PeopleCommand::ProfileBoard { user, .. }))
                        if user == "1"
                )
            })
            .count()
    };
    assert_eq!(asked(&effects), 1);
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert_eq!(editor.theme(), Ok(Some([0x11_22_33, 0x44_55_66])));

    let mut named = widgets;
    named[0].games[0].name = "Celeste".into();
    app.apply(Event::People(PeopleEvent::ProfileBoard {
        user: "1".into(),
        widgets: named.clone(),
    }));
    let fallback = &app
        .state
        .profile_editor
        .as_ref()
        .unwrap()
        .profile
        .as_ref()
        .unwrap()
        .fallback;
    assert_eq!(fallback.widgets, named);
    assert!(fallback.board_named);
    // Read back after a save, it keeps its names and isn't asked for again.
    app.dispatch(Action::ChooseServerTag("9".into()));
    app.dispatch(Action::Place(PlaceAction::SaveProfile));
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::ProfileSaved {
            server: None,
            result: Ok(()),
        },
    ));
    let effects = app.apply(Event::Account(
        Network::Discord,
        AccountEvent::OwnProfile {
            server: None,
            result: Ok(Box::new(profile)),
        },
    ));
    assert_eq!(asked(&effects), 0);
    let fallback = &app
        .state
        .profile_editor
        .as_ref()
        .unwrap()
        .profile
        .as_ref()
        .unwrap()
        .fallback;
    assert_eq!(fallback.widgets, named);
}

#[test]
#[cfg(feature = "discord")]
fn settings_profiles_keep_their_editor_where_the_cards_closes_when_nothing_changed() {
    use icebreak_protocol::chat::OwnProfile;
    let mut app = discord_server();
    let loaded = |app: &mut Application, server: Option<&str>| {
        app.apply(Event::Account(
            Network::Discord,
            AccountEvent::OwnProfile {
                server: server.map(str::to_owned),
                result: Ok(Box::new(OwnProfile {
                    name: String::new(),
                    pronouns: String::new(),
                    bio: String::new(),
                    avatar: None,
                    banner: None,
                    accent: None,
                    fallback: icebreak_model::chat::Profile {
                        name: "Alice".into(),
                        ..Default::default()
                    },
                })),
            },
        ));
    };
    // A server's profile is edited in Settings, from its menu.
    app.dispatch(Action::Place(PlaceAction::EditServerProfile(
        "discord:10".into(),
    )));
    loaded(&mut app, Some("discord:10"));
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.page && !editor.main());
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty(),
        "nothing to save"
    );
    assert!(
        app.state.profile_editor.is_some(),
        "the page is still showing it"
    );
    // So is the main profile's, from the page's first tab, which asks
    // Discord for it.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::EditProfileInSettings))
            .as_slice(),
        [Effect::Backend(Command::Account(
            AccountCommand::OwnProfile { server: None }
        ))]
    ));
    loaded(&mut app, None);
    let editor = app.state.profile_editor.as_ref().unwrap();
    assert!(editor.page && editor.main());
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty()
    );
    assert!(app.state.profile_editor.is_some());
    // The card's Edit Profile closes it, as before.
    app.dispatch(Action::Place(PlaceAction::EditProfile));
    loaded(&mut app, None);
    assert!(!app.state.profile_editor.as_ref().unwrap().page);
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveProfile))
            .is_empty()
    );
    assert!(app.state.profile_editor.is_none());
}

#[test]
fn changing_username_validates_dispatches_and_updates_account_state() {
    let mut app = new_application();
    app.state.discord_mut().username = Some("alice".into());

    // Rejects invalid inputs locally without hitting the backend.
    assert!(
        app.dispatch(Action::Place(PlaceAction::ChangeUsername {
            username: "a".into(),
            password: "pw".into(),
        }))
        .is_empty()
    );
    assert!(app.state.username_error.is_some());

    assert!(
        app.dispatch(Action::Place(PlaceAction::ChangeUsername {
            username: "bad..name".into(),
            password: "pw".into(),
        }))
        .is_empty()
    );
    assert!(app.state.username_error.is_some());

    assert!(
        app.dispatch(Action::Place(PlaceAction::ChangeUsername {
            username: "alice_2".into(),
            password: "".into(),
        }))
        .is_empty()
    );
    assert!(app.state.username_error.is_some());

    // Valid input normalizes and dispatches ChangeUsername.
    let effects = app.dispatch(Action::Place(PlaceAction::ChangeUsername {
        username: " @Alice_2 ".into(),
        password: "secret".into(),
    }));
    assert!(app.state.username_saving);
    assert_eq!(app.state.username_error, None);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Account(AccountCommand::ChangeUsername {
            username,
            password,
        }))] if username == "alice_2" && password == "secret"
    ));

    // Error stops saving and surfaces the message.
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::UsernameChanged(Err("Password does not match.".into())),
    ));
    assert!(!app.state.username_saving);
    assert_eq!(
        app.state.username_error.as_deref(),
        Some("Password does not match.")
    );

    // Success updates account_username and clears error.
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::UsernameChanged(Ok("alice_2".into())),
    ));
    assert!(!app.state.username_saving);
    assert_eq!(app.state.username_error, None);
    assert_eq!(app.state.discord().username.as_deref(), Some("alice_2"));
}
