use super::*;
use icebreak_model::chat::Blocked;

#[test]
fn mentioning_a_member_puts_their_name_in_the_draft() {
    let mut app = staff();
    app.dispatch(Action::SetDraft("thanks".into()));
    app.dispatch(Action::Settings(SettingsAction::MentionPerson("3".into())));
    assert_eq!(app.state.draft(), "thanks @Cara ");
    app.dispatch(Action::Settings(SettingsAction::MentionPerson("1".into())));
    assert_eq!(app.state.draft(), "thanks @Cara ", "not oneself");
}

#[test]
fn calling_someone_starts_the_dm_and_then_its_call() {
    let mut app = staff();
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::CallPerson("4".into()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: true }))] if id == "4"
    ));
    assert!(app.pending_call);
    app.apply(Event::People(PeopleEvent::DmStarted(Err("no".into()))));
    assert!(!app.pending_call, "nothing to call once it failed");
    assert!(
        matches!(
            app.dispatch(Action::Settings(SettingsAction::CallPerson("3".into()))).as_slice(),
            [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: true }))] if id == "3"
        ),
        "Cara isn't a friend, and can be called all the same"
    );
    app.apply(Event::People(PeopleEvent::DmStarted(Err("no".into()))));
    assert!(
        app.dispatch(Action::Settings(SettingsAction::CallPerson("1".into())))
            .is_empty(),
        "not oneself"
    );
    app.state.discord_mut().blocked = vec![Blocked {
        id: "3".into(),
        name: "Cara".into(),
        username: None,
        avatar: None,
    }]
    .into();
    assert!(
        app.dispatch(Action::Settings(SettingsAction::CallPerson("3".into())))
            .is_empty(),
        "not someone blocked"
    );
}

#[test]
fn a_call_from_a_menu_asks_first_unless_told_not_to() {
    let mut app = staff();
    let ask = || {
        Action::Settings(SettingsAction::AskPerson {
            user: "4".into(),
            ask: PersonAsk::Call,
            location: "ContextMenu",
        })
    };
    assert!(app.dispatch(ask()).is_empty(), "nothing goes yet");
    assert!(!app.pending_call);
    assert!(app.state.person_dialog.is_some());
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AnswerPerson(String::new()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: true }))] if id == "4"
    ));
    assert!(app.state.person_dialog.is_none());
    app.apply(Event::People(PeopleEvent::DmStarted(Err("no".into()))));
    app.dispatch(Action::SkipCallPrompt(true));
    assert!(matches!(
        app.dispatch(ask()).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::StartDm { id, discord: true }))] if id == "4"
    ));
    assert!(app.state.person_dialog.is_none());
}

#[test]
fn invite_to_server_lists_where_one_may_invite_but_the_server_theyre_shown_in() {
    let mut app = staff();
    assert!(
        !app.person_choices("4").contains(&InviteToServer),
        "nowhere to invite to"
    );
    with_clubs(&mut app);
    // Discord's client lists every other server, as it doesn't know whom
    // they share with this account.
    assert_eq!(names(app.invite_servers("3")), ["Club"]);
    assert_eq!(
        app.person_choices("4"),
        [
            Profile,
            Mention,
            Message,
            Call,
            AddNote,
            AddNickname,
            ServerNickname,
            InviteToServer,
            Unfriend,
            Ignore,
            Block,
            Roles,
            Timeout,
            Kick,
            Ban,
            CopyId
        ],
        "after Change nickname, before Remove friend, as in Discord's"
    );
    assert!(app.invite_servers("1").is_empty(), "not oneself");
    assert!(app.invite_servers("8").is_empty(), "not a bot");
    // Discord refuses friend requests to bots, so none is offered or sent.
    assert_eq!(app.state.relation("8"), Relation::Bot);
    assert!(!app.person_choices("8").contains(&AddFriend));
    assert!(!app.person_choices("8").contains(&Call), "nor a call");
    assert!(app.dispatch(Action::Befriend("8".into())).is_empty());
    assert!(!app.person_choices("1").contains(&InviteToServer));
    // Away from the server, its own members may be invited to it too.
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::DirectMessages,
    )));
    assert_eq!(names(app.invite_servers("4")), ["Test", "Club"]);
    assert_eq!(
        app.person_choices("4"),
        [
            Profile,
            Message,
            Call,
            AddNote,
            AddNickname,
            InviteToServer,
            Unfriend,
            Ignore,
            Block,
            CopyId
        ],
        "a friend's"
    );
}

#[test]
fn inviting_someone_sends_them_a_link_to_the_first_channel_by_position() {
    let mut app = staff();
    with_clubs(&mut app);
    let invite = |app: &mut Application, server: &str| {
        app.dispatch(Action::Place(PlaceAction::InviteToServer {
            user: "3".into(),
            server: server.into(),
        }))
    };
    assert!(matches!(
        invite(&mut app, "discord:50").as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SendInvite { user, room, link: None }))]
            if user == "3" && room == "discord:50:54"
    ));
    assert!(
        invite(&mut app, "discord:60").is_empty(),
        "the server doesn't let her"
    );
    assert!(
        invite(&mut app, SERVER).is_empty(),
        "Cara is shown as its member"
    );
    app.apply(Event::Server(ServerEvent::InviteSent {
        user: "3".into(),
        room: "discord:50:54".into(),
        result: Err("Couldn't send the invite: no".into()),
    }));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Couldn't send the invite: no")
    );
}

#[test]
fn the_invite_dialog_sends_its_link_to_a_friend_once() {
    let mut app = staff();
    app.state.invite = Some(InviteDialog {
        server: "Club".into(),
        room: "discord:50:54".into(),
        channel: "general".into(),
        voice: false,
        max_age: 604_800,
        max_uses: 0,
        link: None,
        making: true,
        invited: Vec::new(),
        error: None,
    });
    let invite = |app: &mut Application, user: &str| {
        app.dispatch(Action::Place(PlaceAction::InviteFriend(user.into())))
    };
    let sent = |app: &mut Application, result| {
        app.apply(Event::Server(ServerEvent::InviteSent {
            user: "4".into(),
            room: "discord:50:54".into(),
            result,
        }));
        app.state.invite.clone().unwrap()
    };
    assert!(invite(&mut app, "4").is_empty(), "no link to send yet");
    let dialog = app.state.invite.as_mut().unwrap();
    dialog.making = false;
    dialog.link = Some("https://discord.gg/abc".into());
    assert!(invite(&mut app, "3").is_empty(), "Cara isn't a friend");
    assert!(matches!(
        invite(&mut app, "4").as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::SendInvite { user, link: Some(link), .. }))]
            if user == "4" && link == "https://discord.gg/abc"
    ));
    assert!(invite(&mut app, "4").is_empty(), "it's on its way");
    // One that didn't go says why in the dialog, and can be tried again.
    let failed = sent(&mut app, Err("no".into()));
    assert_eq!((failed.invited, failed.error), (vec![], Some("no".into())));
    assert_eq!(app.state.notice, None);
    assert_eq!(invite(&mut app, "4").len(), 1);
    let gone = sent(&mut app, Ok(()));
    assert_eq!((gone.invited, gone.error), (vec![("4".into(), true)], None));
    assert!(invite(&mut app, "4").is_empty(), "once");
}

#[test]
fn the_compact_voice_menu_keeps_call_controls_and_permitted_moderation() {
    let app = staff();
    assert_eq!(
        app.voice_person_choices(LOUNGE, "4"),
        [
            Profile,
            Message,
            LocalMute,
            SoundboardMute,
            DisableVideo,
            MoveTo,
            ServerMute,
            ServerDeafen,
            Disconnect,
            CopyId
        ]
    );
    // Her own, in the call on another client: no mute of her own here,
    // and she moves by joining, so not disconnecting.
    assert_eq!(
        app.voice_person_choices(LOUNGE, "1"),
        [Profile, MoveTo, ServerMute, ServerDeafen, CopyId]
    );
    // Without the voice permissions, and for someone not in the call.
    let crew = server(&["20"]);
    let dave = crew.voice_person_choices(LOUNGE, "4");
    assert!(!dave.contains(&ServerMute) && !dave.contains(&Disconnect) && !dave.contains(&MoveTo));
    assert!(dave.contains(&LocalMute));
    assert!(!app.voice_person_choices(LOUNGE, "3").contains(&LocalMute));
    // Elsewhere than a server's channel, only the volume.
    assert!(
        app.voice_person_choices("!room:test", "@bob:test")
            .is_empty()
    );
}

#[test]
fn move_to_lists_the_other_voice_channels_one_may_move_them_to() {
    let app = staff();
    let names = |targets: Vec<(String, String)>| {
        targets
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>()
    };
    // Vault is closed to Dave and to her alike, but Cara, a Lead, may join it.
    assert_eq!(names(app.move_targets(LOUNGE, "4")), ["Den"]);
    assert_eq!(names(app.move_targets(LOUNGE, "1")), ["Den"]);
    assert!(
        app.move_targets(LOUNGE, "3").is_empty(),
        "Cara isn't in voice"
    );
    assert!(
        server(&["20"]).move_targets(LOUNGE, "4").is_empty(),
        "no Move Members"
    );
}

#[test]
fn move_to_moves_someone_else_and_joins_for_this_account() {
    const DEN: &str = "discord:10:13";
    let mut app = staff();
    let moved = |action: Option<Action>, who: &str| {
        matches!(action, Some(Action::Settings(SettingsAction::ChangeMember {
            place,
            user,
            change: MemberChange::Move(Some(to)),
        })) if place == LOUNGE && user == who && to == DEN)
    };
    let joined =
        |action: Option<Action>| matches!(action, Some(Action::RequestJoinVoice(to)) if to == DEN);
    // Dave is moved there; Alice, on another client, joins it from here.
    assert!(moved(app.move_to(LOUNGE, "4", DEN), "4"));
    assert!(joined(app.move_to(LOUNGE, "1", DEN)));
    // Only onto a channel Move to offers: not the one they're in, one
    // closed to them or a text channel, and not for someone who isn't in
    // voice.
    for to in [LOUNGE, "discord:10:14", GENERAL] {
        assert!(app.move_to(LOUNGE, "4", to).is_none(), "{to}");
    }
    assert!(
        app.move_to(LOUNGE, "3", DEN).is_none(),
        "Cara isn't in voice"
    );
    // Without Move Members, only herself.
    let crew = server(&["20"]);
    assert!(crew.move_to(LOUNGE, "4", DEN).is_none());
    assert!(joined(crew.move_to(LOUNGE, "1", DEN)));
    // Moving Dave sends what Move to sends.
    let action = app.move_to(LOUNGE, "4", DEN).unwrap();
    let sent = app.dispatch(action);
    assert!(matches!(
        sent.as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::Member {
            server,
            user,
            change: MemberChange::Move(Some(to)),
        }))] if server == SERVER && user == "4" && to == DEN
    ));
}

#[test]
fn server_mute_deafen_move_and_disconnect_change_straight_from_the_menu() {
    let mut app = staff();
    let mut change = |user: &str, change: MemberChange| {
        let sent = app.dispatch(Action::Settings(SettingsAction::ChangeMember {
            place: LOUNGE.into(),
            user: user.into(),
            change: change.clone(),
        }));
        matches!(
            sent.as_slice(),
            [Effect::Backend(Command::People(PeopleCommand::Member { server, user: to, change: sent }))]
                if server == SERVER && to == user && *sent == change
        )
    };
    assert!(change("4", MemberChange::ServerMute(false)));
    assert!(change("4", MemberChange::ServerDeafen(true)));
    assert!(change(
        "4",
        MemberChange::Move(Some("discord:10:13".into()))
    ));
    assert!(change("4", MemberChange::Move(None)));
    assert!(
        !change("4", MemberChange::Move(Some("discord:10:14".into()))),
        "closed to him"
    );
    assert!(
        !change("1", MemberChange::Move(None)),
        "she leaves by herself"
    );
    assert!(
        !change("3", MemberChange::ServerMute(true)),
        "Cara isn't in voice"
    );
}
