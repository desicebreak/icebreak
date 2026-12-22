use super::*;
use icebreak_model::chat::VoicePerson;
use icebreak_model::voice::{Phase, State};

#[test]
fn the_voice_panels_channel_line_opens_the_call_unless_it_shows() {
    let mut app = connected();
    assert!(app.dispatch(Action::GoToCall).is_empty(), "no call");
    app.state.voice.room = Some("lounge".into());
    app.state.voice.phase = Phase::Connected;
    // From a DM: to the channel's server, and the channel's call.
    app.dispatch(Action::GoToCall);
    assert_eq!(app.state.navigation, Navigation::Server("friends".into()));
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));
    assert!(!app.state.voice_chat);
    assert!(app.dispatch(Action::GoToCall).is_empty(), "already there");
    // A preview voice room has no chat; a Discord voice channel's has.
    let lounge = app.state.rooms.iter_mut().find(|room| room.id == "lounge");
    Arc::make_mut(lounge.unwrap()).network = Network::Discord;
    app.dispatch(Action::ShowVoiceChat(true));
    assert!(
        app.dispatch(Action::GoToCall).is_empty(),
        "its chat is beside the same call"
    );
    assert!(app.state.voice_chat);
    // From another channel of the server.
    app.dispatch(Action::SelectRoom("games".into()));
    app.dispatch(Action::GoToCall);
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));
    // A DM's call goes to the DM, from the server or the friends list.
    app.state.voice.room = Some("dm".into());
    app.dispatch(Action::GoToCall);
    assert_eq!(app.state.navigation, Navigation::DirectMessages);
    assert_eq!(app.state.selected.as_deref(), Some("dm"));
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    app.dispatch(Action::GoToCall);
    assert_eq!(app.state.dm_screen, None);
    assert_eq!(app.state.selected.as_deref(), Some("dm"));
}

#[test]
fn someone_in_a_voice_channel_has_a_card_without_being_listed() {
    let mut app = bob_live_in_lounge();
    app.dispatch(Action::SelectRoom("lounge".into()));
    app.dispatch(Action::ShowProfile {
        user: "@bob:test".into(),
        large: false,
    });
    let view = app.state.profile.as_ref().expect("a card");
    assert_eq!(view.profile.name, "Bob");
}

#[test]
fn clicking_someone_sharing_from_outside_a_call_asks_then_watches_once_connected() {
    let mut app = bob_live_in_lounge();
    assert!(watches(&show_bob(&mut app)).is_empty());
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));
    assert_eq!(app.state.switch_voice.as_deref(), Some("lounge"));
    assert!(app.state.pending_watch.is_some());
    // Cancelling keeps the channel shown and forgets the stream.
    app.dispatch(Action::CancelVoiceSwitch);
    assert!(app.state.pending_watch.is_none() && app.state.switch_voice.is_none());
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));

    show_bob(&mut app);
    // Not in a call, joining leaves none.
    assert!(matches!(
        app.dispatch(Action::ConfirmVoiceSwitch).as_slice(),
        [Effect::Backend(Command::Voice(icebreak_model::voice::Command::Join(room)))] if room == "lounge"
    ));
    let me = || in_call("@alice:test", true, false);
    assert!(watches(&app.apply(call(Phase::Joining, "lounge", vec![me()]))).is_empty());
    // Discord drops a watch before the call connects, and Bob may show
    // sharing only after.
    assert!(watches(&app.apply(call(Phase::Connected, "lounge", vec![me()]))).is_empty());
    let bob = in_call("@bob:test", false, true);
    assert_eq!(
        watches(&app.apply(call(Phase::Connected, "lounge", vec![me(), bob.clone()]))),
        ["@bob:test"]
    );
    assert!(app.state.pending_watch.is_none());
    // Watched once.
    assert!(watches(&app.apply(call(Phase::Connected, "lounge", vec![me(), bob]))).is_empty());
}

#[test]
fn clicking_someone_sharing_from_another_call_switches_and_forgets_a_failed_join() {
    let mut app = bob_live_in_lounge();
    let me = || in_call("@alice:test", true, false);
    app.apply(call(Phase::Connected, "party-voice", vec![me()]));
    show_bob(&mut app);
    assert_eq!(app.state.switch_voice.as_deref(), Some("lounge"));
    assert!(matches!(
        app.dispatch(Action::ConfirmVoiceSwitch).as_slice(),
        [
            Effect::Backend(Command::Voice(icebreak_model::voice::Command::Leave)),
            Effect::Backend(Command::Voice(icebreak_model::voice::Command::Join(room))),
        ] if room == "lounge"
    ));
    // Leaving the other call keeps the stream to watch.
    app.apply(Event::Voice(State::default()));
    app.apply(call(Phase::Joining, "lounge", vec![]));
    assert!(app.state.pending_watch.is_some());
    // Joining failed.
    app.apply(Event::Voice(State {
        error: Some("Discord voice took too long to connect. Try again.".into()),
        ..Default::default()
    }));
    assert!(app.state.pending_watch.is_none());
    let bob = in_call("@bob:test", false, true);
    assert!(watches(&app.apply(call(Phase::Connected, "lounge", vec![me(), bob]))).is_empty());
}

#[test]
fn clicking_someone_in_the_call_shows_it_and_watches_at_once() {
    let mut app = bob_live_in_lounge();
    let me = |streaming| in_call("@alice:test", true, streaming);
    let bob = in_call("@bob:test", false, true);
    app.apply(call(Phase::Connected, "lounge", vec![me(true), bob]));
    assert_eq!(watches(&show_bob(&mut app)), ["@bob:test"]);
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));
    assert!(app.state.switch_voice.is_none() && app.state.pending_watch.is_none());
    // Not one's own stream.
    app.dispatch(Action::Open("general".into()));
    let effects = app.dispatch(Action::ShowVoicePerson {
        room: "lounge".into(),
        user: "@alice:test".into(),
    });
    assert!(watches(&effects).is_empty() && app.state.pending_watch.is_none());
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));

    // Until Bob shows sharing in the call, it waits; another room or
    // leaving forgets it.
    app.apply(call(Phase::Connected, "lounge", vec![me(false)]));
    assert!(watches(&show_bob(&mut app)).is_empty());
    assert!(app.state.pending_watch.is_some());
    app.dispatch(Action::Open("general".into()));
    assert!(app.state.pending_watch.is_none());
    show_bob(&mut app);
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Leave));
    assert!(app.state.pending_watch.is_none());
}

#[test]
fn clicking_someone_with_only_a_camera_shows_the_channel_without_joining() {
    let mut app = connected();
    let lounge = app
        .state
        .rooms
        .iter_mut()
        .map(Arc::make_mut)
        .find(|room| room.id == "lounge")
        .unwrap();
    lounge.people = vec![VoicePerson {
        id: "@bob:test".into(),
        name: "Bob".into(),
        video: true,
        ..Default::default()
    }];
    let effects = show_bob(&mut app);
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Backend(Command::Voice(_))))
    );
    assert!(app.state.switch_voice.is_none() && app.state.pending_watch.is_none());
    assert!(!app.state.voice.active());
}

#[test]
fn clicking_a_voice_channel_joins_it_where_you_are_and_asks_before_leaving_another() {
    let mut app = new_application();
    app.dispatch(Action::Preview);
    assert_eq!(app.state.selected.as_deref(), Some("general"));
    // Joining keeps the channel on screen, as Discord's client does: the
    // call shows in the voice dock.
    app.dispatch(Action::SelectRoom("lounge".into()));
    assert_eq!(app.state.voice.room.as_deref(), Some("lounge"));
    assert_eq!(app.state.selected.as_deref(), Some("general"));
    // Clicking the channel you are in shows its call.
    app.dispatch(Action::SelectRoom("lounge".into()));
    assert_eq!(app.state.selected.as_deref(), Some("lounge"));
    assert!(app.state.switch_voice.is_none());
    // Another server's channel asks first, and still doesn't show.
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("coop".into()),
    )));
    app.dispatch(Action::SelectRoom("looking-for-group".into()));
    app.dispatch(Action::SelectRoom("party-voice".into()));
    assert_eq!(app.state.voice.room.as_deref(), Some("lounge"));
    assert_eq!(app.state.switch_voice.as_deref(), Some("party-voice"));
    app.dispatch(Action::CancelVoiceSwitch);
    assert_eq!(app.state.voice.room.as_deref(), Some("lounge"));
    app.dispatch(Action::SelectRoom("party-voice".into()));
    app.dispatch(Action::ConfirmVoiceSwitch);
    assert_eq!(app.state.voice.room.as_deref(), Some("party-voice"));
    assert_eq!(app.state.selected.as_deref(), Some("looking-for-group"));
    // The voice dock's channel line goes to the call.
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    app.dispatch(Action::Open("party-voice".into()));
    assert_eq!(app.state.selected.as_deref(), Some("party-voice"));
    assert!(!app.state.voice_chat);
    // Coming back to a server restores its voice channel without joining it.
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    app.dispatch(Action::Voice(icebreak_model::voice::Command::Leave));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("coop".into()),
    )));
    assert_eq!(app.state.selected.as_deref(), Some("party-voice"));
    assert!(!app.state.voice.active() && app.state.switch_voice.is_none());
    app.dispatch(Action::SelectRoom("party-voice".into()));
    assert_eq!(app.state.voice.room.as_deref(), Some("party-voice"));
}

#[test]
fn a_voice_channel_whose_chat_mentions_you_opens_its_chat_as_it_joins() {
    let mut app = connected();
    let id = "discord:10:11";
    let mut room = preview_room(id, "Lounge", false, 3);
    room.voice = true;
    room.mentions = 1;
    app.state.discord_mut().online = true;
    app.state.rooms.push(Arc::new(room));
    Arc::make_mut(&mut app.state.servers[0])
        .channels
        .push(id.into());
    assert!(
        app.state
            .rooms
            .iter()
            .any(|room| room.id == id && room.voice_chat())
    );
    let server = app.state.servers[0].id.clone();
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server(server),
    )));

    let effects = app.dispatch(Action::SelectRoom(id.into()));
    assert_eq!(app.state.selected.as_deref(), Some(id));
    assert!(app.state.voice_chat);
    assert!(effects.iter().any(|effect| matches!(
        effect, Effect::Backend(Command::Voice(icebreak_model::voice::Command::Join(room))) if room == id
    )));
}

#[test]
fn a_discord_voice_channels_chat_opens_without_joining_it() {
    let mut app = connected();
    let id = "discord:10:11";
    let mut room = preview_room(id, "Lounge", false, 3);
    room.voice = true;
    room.join_locked = true;
    app.state.discord_mut().online = true;
    app.state.rooms.push(Arc::new(room));
    Arc::make_mut(&mut app.state.servers[0])
        .channels
        .push(id.into());
    let opens = |effects: &[Effect]| {
        effects.iter().any(|effect| {
            matches!(
                effect, Effect::Backend(Command::Room(RoomCommand::Open(room))) if room == id
            )
        })
    };

    // Going to it shows its call, and loads no messages.
    let effects = app.dispatch(Action::Open(id.into()));
    assert!(!opens(&effects));
    assert!(!app.state.shows_text() && !app.state.can_write());
    assert!(app.dispatch(Action::Earlier).is_empty());
    assert!(app.state.menu_choices(id).contains(&MenuChoice::OpenChat));

    // Its chat opens without joining, which its roles don't allow.
    let effects = app.dispatch(Action::OpenChat(id.into()));
    assert!(opens(&effects));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Backend(Command::Voice(_))))
    );
    assert!(app.state.voice_chat && !app.state.can_join_voice(id));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: id.into(),
        messages: timeline(vec![]),
    }));
    assert!(app.state.can_write());
    app.dispatch(Action::SetDraft("Hello from voice chat".into()));
    assert!(matches!(
        send_command(app.dispatch(Action::Send)),
        Command::Room(RoomCommand::Send { room, body, .. }) if room == id && body == "Hello from voice chat"
    ));
    assert!(app.dispatch(Action::Earlier).iter().any(|effect| matches!(
        effect, Effect::Backend(Command::Room(RoomCommand::Earlier(room))) if room == id
    )));

    // The header switches back to its call and to its chat again.
    let effects = app.dispatch(Action::ShowVoiceChat(false));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::CloseRoom))
    )));
    assert!(!app.state.voice_chat && !app.state.can_write());
    assert!(opens(&app.dispatch(Action::ShowVoiceChat(true))));
    assert!(
        app.state.voice_chat && !app.state.room_ready && app.state.messages.is_empty(),
        "wait for current messages before showing the chat again"
    );

    app.state
        .rooms
        .iter_mut()
        .map(Arc::make_mut)
        .find(|room| room.id == id)
        .unwrap()
        .read_only = true;
    assert!(!app.state.can_write());
}
