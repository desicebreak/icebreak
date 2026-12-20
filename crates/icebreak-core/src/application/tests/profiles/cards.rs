use super::*;
use icebreak_model::chat::{ProfileFriend, ServerPreview, TagServer, TagServerAnswer};

#[test]
fn discord_profiles_show_the_kept_one_until_discord_answers() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        conversations: vec![Arc::new(Conversation {
            id: "30".into(),
            name: "Ann".into(),
            person: Some("7".into()),
            people: 2,
            ..Default::default()
        })],
        ..Default::default()
    }));
    let ann = |bio: &str| Profile {
        id: "7".into(),
        name: "Ann".into(),
        handle: "ann".into(),
        bio: bio.into(),
        ..Default::default()
    };
    app.dispatch(Action::ShowDmProfile("discord:@me:30".into()));
    app.apply(Event::People(PeopleEvent::KeptProfile {
        user: "7".into(),
        profile: Box::new(ann("Old")),
    }));
    let view = app.state.profile.as_ref().unwrap();
    assert!(view.loading && view.kept);
    assert_eq!(view.profile.bio, "Old");
    app.apply(Event::People(PeopleEvent::Profile {
        user: "7".into(),
        result: Ok(Box::new(ann("New"))),
    }));
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.loading && !view.kept);
    assert_eq!(view.profile.bio, "New");

    // Offline, the kept one stays, without a note.
    app.dispatch(Action::ShowDmProfile("discord:@me:30".into()));
    app.apply(Event::People(PeopleEvent::KeptProfile {
        user: "7".into(),
        profile: Box::new(ann("Old")),
    }));
    app.apply(Event::People(PeopleEvent::Profile {
        user: "7".into(),
        result: Err("offline".into()),
    }));
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.loading && view.note.is_none());
    assert_eq!(view.profile.bio, "Old");
}

#[test]
fn a_profile_card_messages_its_person_in_their_dm() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let snapshot = |dms: &[(&str, &str)]| Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: vec!["2".into(), "3".into()].into(),
        conversations: dms
            .iter()
            .map(|(id, person)| Conversation {
                id: (*id).into(),
                name: "DM".into(),
                person: Some((*person).into()),
                people: 2,
                ..Default::default()
            })
            .map(Arc::new)
            .collect(),
        ..Default::default()
    };
    let sends = |effects: &[Effect], to: &str, text: &str| {
        effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::Room(RoomCommand::Send { room, body, reply: None, .. })) if room == to && body == text
        ))
    };
    let message = |user: &str, text: &str| Action::MessageFromProfile {
        user: user.into(),
        text: text.into(),
    };
    let mut app = new_application();
    app.apply(discord_event(snapshot(&[("30", "2")])));
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));

    let ready = |app: &mut Application, room: &str| {
        app.apply(Event::Room(RoomEvent::Timeline {
            room: room.into(),
            messages: timeline(vec![]),
        }))
    };

    // A listed DM opens and the message goes once it can, leaving its
    // composer as it was.
    app.state
        .drafts
        .insert("discord:@me:30".into(), "half written".into());
    let effects = app.dispatch(message("2", "hi Ann"));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:30"));
    assert!(
        !sends(&effects, "discord:@me:30", "hi Ann"),
        "not before it's ready"
    );
    assert!(sends(
        &ready(&mut app, "discord:@me:30"),
        "discord:@me:30",
        "hi Ann"
    ));
    assert_eq!(app.state.drafts["discord:@me:30"], "half written");
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "discord:@me:30".into(),
        body: "hi Ann".into(),
        result: Ok(()),
    }));
    assert_eq!(app.state.drafts["discord:@me:30"], "half written");

    // Nothing goes empty, to oneself, or to someone Icebreak can't message.
    for (user, text) in [("2", "  "), ("1", "hi me"), ("9", "hi")] {
        assert!(app.dispatch(message(user, text)).is_empty(), "{user}");
    }

    // Waving or messaging from a profile also sends when that DM is already open.
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:30"));
    assert!(sends(
        &app.dispatch(message("2", "\u{1F44B}")),
        "discord:@me:30",
        "\u{1F44B}"
    ));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "discord:@me:30".into(),
        body: "\u{1F44B}".into(),
        result: Ok(()),
    }));

    // Without a DM, one starts, and the message goes once it opens; another
    // DM opening first gets nothing.
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    assert!(matches!(
        app.dispatch(message("3", "hi Bob")).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: true }))] if id == "3"
    ));
    app.apply(Event::People(PeopleEvent::DmStarted(Ok(
        "discord:@me:31".into()
    ))));
    app.apply(discord_event(snapshot(&[("30", "2"), ("31", "3")])));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:31"));
    assert!(sends(
        &ready(&mut app, "discord:@me:31"),
        "discord:@me:31",
        "hi Bob"
    ));
    assert!(app.pending_message.is_none());

    // Leaving the DM before it's ready drops the message.
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    app.dispatch(message("3", "hi"));
    app.dispatch(Action::Open("discord:@me:30".into()));
    assert!(!sends(
        &ready(&mut app, "discord:@me:30"),
        "discord:@me:30",
        "hi"
    ));
    assert!(app.pending_message.is_none());

    // One that couldn't start drops its message.
    app.apply(discord_event(snapshot(&[("30", "2")])));
    app.dispatch(message("3", "hi again"));
    app.apply(Event::People(PeopleEvent::DmStarted(Err(
        "Could not start the DM".into(),
    ))));
    assert!(app.pending_message.is_none());
}

#[test]
fn a_one_to_one_dm_shows_its_persons_profile_beside_it() {
    use icebreak_discord_api::service::{Conversation, Snapshot, Status};
    let dm = |id: &str, person: &str, people| Conversation {
        id: id.into(),
        name: format!("DM {id}"),
        person: Some(person.into()),
        people,
        group: people > 2,
        ..Default::default()
    };
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        conversations: vec![
            Arc::new(dm("30", "7", 2)),
            Arc::new(dm("31", "8", 2)),
            Arc::new(dm("32", "9", 3)),
        ],
        ..Default::default()
    }));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:30"));
    assert!(app.state.panel_profile.is_none(), "hidden until shown");

    let fetches = |effects: &[Effect]| -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::People(PeopleCommand::Profile { user, .. })) => {
                    Some(user.clone())
                }
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        fetches(&app.dispatch(Action::ShowProfilePanel(true))),
        ["7"]
    );
    let view = app.state.panel_profile.as_ref().unwrap();
    assert!(view.loading && view.profile.name == "DM 30");
    app.apply(Event::People(PeopleEvent::Profile {
        user: "7".into(),
        result: Ok(Box::new(Profile {
            id: "7".into(),
            name: "Ann".into(),
            bio: "Hi".into(),
            ..Default::default()
        })),
    }));
    assert_eq!(app.state.panel_profile.as_ref().unwrap().profile.bio, "Hi");
    assert!(
        fetches(&app.dispatch(Action::SelectRoom("discord:@me:30".into()))).is_empty(),
        "the same person isn't fetched again"
    );

    // It follows the open DM, and a group DM has none.
    assert_eq!(
        fetches(&app.dispatch(Action::SelectRoom("discord:@me:31".into()))),
        ["8"]
    );
    // A mutual friend opens full size, fetched as their DM shows them.
    app.apply(Event::People(PeopleEvent::Profile {
        user: "8".into(),
        result: Ok(Box::new(Profile {
            id: "8".into(),
            name: "Bea".into(),
            friends: vec![ProfileFriend {
                id: "7".into(),
                name: "Ann".into(),
                avatar: Some("ann.png".into()),
            }],
            ..Default::default()
        })),
    }));
    let effects = app.dispatch(Action::ShowFriendProfile {
        user: "7".into(),
        large: false,
    });
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::People(PeopleCommand::Profile { room, user, .. })) if room == "discord:@me:30" && user == "7"
    )));
    let view = app.state.profile.as_ref().unwrap();
    assert!(!view.large && view.profile.name == "Ann");
    assert_eq!(view.profile.avatar.as_deref(), Some("ann.png"));
    assert!(
        app.dispatch(Action::ShowFriendProfile {
            user: "99".into(),
            large: true
        })
        .is_empty(),
        "only those listed"
    );

    app.dispatch(Action::SelectRoom("discord:@me:32".into()));
    assert!(app.state.panel_profile.is_none());
    app.dispatch(Action::SelectRoom("discord:@me:31".into()));
    app.dispatch(Action::ShowProfilePanel(false));
    assert!(app.state.panel_profile.is_none());
}

#[test]
fn a_servers_card_asks_for_what_it_shows_once() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::Server;
    let mut app = connected();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        servers: vec![marked(
            Server {
                id: "10".into(),
                name: "Test".into(),
                ..Default::default()
            },
            &[],
        )],
        ..Default::default()
    }));
    let asked = |effects: &[Effect]| -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::Server(ServerCommand::ServerPreview { server })) => {
                    Some(server.clone())
                }
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        asked(&app.dispatch(Action::PreviewServer("discord:10".into()))),
        ["discord:10"]
    );
    assert!(
        app.state.server_previews.is_empty(),
        "nothing shows until Discord answers"
    );
    app.apply(Event::Server(ServerEvent::ServerPreview {
        server: "discord:10".into(),
        result: Ok(ServerPreview {
            online: Some(3999),
            discoverable: true,
        }),
    }));
    let preview = app
        .state
        .server_previews
        .get("discord:10")
        .expect("what Discord said");
    assert_eq!(preview.online, Some(3999));
    assert!(preview.discoverable);
    assert!(
        asked(&app.dispatch(Action::PreviewServer("discord:10".into()))).is_empty(),
        "the server's answer stands"
    );
    assert!(
        asked(&app.dispatch(Action::PreviewServer("friends".into()))).is_empty(),
        "only Discord's servers have one"
    );
}

#[test]
fn a_server_tags_card_asks_for_its_servers_profile_and_keeps_the_answer() {
    use icebreak_discord_api::service::{Snapshot, Status};
    let mut app = connected();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        ..Default::default()
    }));
    let asked = |effects: &[Effect]| -> Vec<String> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::Server(ServerCommand::TagServer { server })) => {
                    Some(server.clone())
                }
                _ => None,
            })
            .collect()
    };
    // The account needn't be in the server: the tag's card asks all the same.
    assert_eq!(
        asked(&app.dispatch(Action::OpenServerTag("discord:10".into()))),
        ["discord:10"]
    );
    assert_eq!(
        app.state.tag_server, None,
        "the card shows the tag alone until Discord answers"
    );
    let shown = TagServer {
        name: "Aliens".into(),
        description: "We come in peace".into(),
        members: Some(4644),
        online: Some(1200),
        ..Default::default()
    };
    let answer = |server: &str, result: TagServerAnswer| {
        Event::Server(ServerEvent::TagServer {
            server: server.into(),
            result,
        })
    };
    app.apply(answer("discord:10", Ok(Some(shown.clone()))));
    let kept = Some(("discord:10".to_owned(), Ok(Some(shown))));
    assert_eq!(app.state.tag_server, kept);
    // Opened again, it asks again, which Discord's service answers from what
    // it fetched lately; a failure then leaves what the card showed.
    assert_eq!(
        asked(&app.dispatch(Action::OpenServerTag("discord:10".into()))),
        ["discord:10"]
    );
    app.apply(answer("discord:10", Err("Discord is out of reach".into())));
    assert_eq!(app.state.tag_server, kept);
    // Only the last server's answer is kept: a private one, then one that
    // failed, which opening its card again forgets while it asks anew.
    app.apply(answer("discord:11", Ok(None)));
    assert_eq!(app.state.tag_server, Some(("discord:11".into(), Ok(None))));
    app.apply(answer("discord:12", Err("Discord is out of reach".into())));
    assert_eq!(
        asked(&app.dispatch(Action::OpenServerTag("discord:12".into()))),
        ["discord:12"]
    );
    assert_eq!(app.state.tag_server, None, "it loads again");
    assert!(
        asked(&app.dispatch(Action::OpenServerTag("friends".into()))).is_empty(),
        "only Discord's servers have tags"
    );
}
