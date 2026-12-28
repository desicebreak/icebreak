//! Headless tests for Voice & Calls: voice stage, sidebar dock, mute/deafen,
//! voice chat toggle, switch-voice confirmation, and incoming call banner.
use icebreak_model::capability::Capability;

use std::sync::Arc;

use icebreak_app_state::Action;
use rune::{Key, KeyEvent, Mods};

use super::{press, preview};

#[test]
fn voice_channel_joins_mutes_deafens_toggles_chat_and_disconnects() {
    let mut runtime = preview();
    let voice_room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let room = state
            .rooms
            .iter_mut()
            .find(|r| r.voice)
            .expect("preview has a voice channel");
        Arc::make_mut(room).network = icebreak_model::network::Network::Discord;
        room.id.clone()
    };

    runtime.state.dispatch(Action::Open(voice_room.clone()));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("voice/stage").is_some(), "voice stage opens");
    assert!(
        runtime.find("stage/join").is_some(),
        "Join Voice button shows"
    );

    press(&mut runtime, "stage/join");
    assert!(runtime.state.client.state().voice.active());
    assert_eq!(
        runtime.state.client.state().voice.room.as_deref(),
        Some(voice_room.as_str())
    );
    assert!(runtime.find("voice/dock").is_some(), "voice dock shows");

    let initially_muted = runtime.state.client.state().voice.muted;
    // Mute and deafen are the account card's, as in the iced window.
    press(&mut runtime, "account/mic");
    assert_eq!(runtime.state.client.state().voice.muted, !initially_muted);

    press(&mut runtime, "account/headphones");
    assert!(runtime.state.client.state().voice.deafened);

    // Toggle voice text chat on and back to voice stage.
    press(&mut runtime, "voice/chat-toggle");
    assert!(runtime.state.client.state().voice_chat);
    assert!(
        runtime.find("composer").is_some(),
        "voice text chat shows composer"
    );

    press(&mut runtime, "voice/chat-toggle");
    assert!(!runtime.state.client.state().voice_chat);
    assert!(runtime.find("voice/stage").is_some());

    // A wide window has room for both, a narrow one shows the chat alone.
    runtime.set_viewport((1600.0, 900.0), 1.0);
    press(&mut runtime, "voice/chat-toggle");
    let rect = |runtime: &rune::Runtime<crate::window::Window>, key: &str| {
        let elements = runtime.elements();
        elements
            .iter()
            .find(|element| element.key.as_deref() == Some(key))
            .map(|element| element.rect)
    };
    let stage = rect(&runtime, "voice/stage").expect("the call stays");
    let chat = rect(&runtime, "voice/chat").expect("its chat beside it");
    assert!(stage[0] + stage[2] <= chat[0], "{stage:?} {chat:?}");
    assert!(stage[2] > 400.0 && chat[2] >= 380.0, "{stage:?} {chat:?}");
    assert!(runtime.find("composer").is_some());
    runtime.set_viewport((900.0, 900.0), 1.0);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("voice/stage").is_none());
    assert!(runtime.find("composer").is_some());
    runtime.set_viewport((1600.0, 900.0), 1.0);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "voice/chat-close");
    assert!(!runtime.state.client.state().voice_chat);

    // Disconnect via the sidebar dock.
    press(&mut runtime, "voice/leave");
    assert!(!runtime.state.client.state().voice.active());
    assert!(runtime.find("voice/dock").is_none());
}

#[test]
fn switching_voice_channels_asks_for_confirmation_and_cancels_on_escape() {
    let mut runtime = preview();
    let voice_rooms: Vec<String> = runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .filter(|r| r.voice)
        .map(|r| r.id.clone())
        .collect();
    let first = voice_rooms.first().cloned().expect("first voice channel");
    let second = if let Some(id) = voice_rooms.get(1) {
        id.clone()
    } else {
        // Add a second voice channel in preview state for switching.
        let mut extra = (**runtime
            .state
            .client
            .state()
            .rooms
            .iter()
            .find(|r| r.id == first)
            .unwrap())
        .clone();
        extra.id = "voice-second".into();
        extra.name = "Lounge".into();
        runtime.state.client.app.state.rooms.push(Arc::new(extra));
        "voice-second".to_owned()
    };

    runtime
        .state
        .dispatch(Action::RequestJoinVoice(first.clone()));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().voice.room.as_deref(),
        Some(first.as_str())
    );

    runtime
        .state
        .dispatch(Action::RequestJoinVoice(second.clone()));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.find("voice/switch-modal").is_some(),
        "switch confirmation modal opens"
    );

    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.client.state().switch_voice.is_none());
    assert_eq!(
        runtime.state.client.state().voice.room.as_deref(),
        Some(first.as_str())
    );

    runtime
        .state
        .dispatch(Action::RequestJoinVoice(second.clone()));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "voice/switch-confirm");
    assert_eq!(
        runtime.state.client.state().voice.room.as_deref(),
        Some(second.as_str())
    );
}

#[test]
fn incoming_dm_call_shows_banner_with_accept_and_decline() {
    let mut runtime = preview();
    let dm_id = {
        let state = &mut runtime.state.client.app.state;
        let dm = state
            .rooms
            .iter_mut()
            .find(|r| r.direct)
            .expect("preview has a DM");
        let dm = Arc::make_mut(dm);
        dm.voice = true;
        dm.capabilities.insert(Capability::DmCalls);
        dm.incoming = true;
        dm.id.clone()
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("voice/incoming").is_some());
    assert!(runtime.find("voice/incoming-decline").is_some());
    press(&mut runtime, "voice/incoming-accept");
    assert_eq!(
        runtime.state.client.state().voice.room.as_deref(),
        Some(dm_id.as_str())
    );
}

/// In a Discord call in the sidebar's width, the dock's status keeps room
/// beside Leave voice, and every button stays inside the dock: noise
/// suppression and the soundboard, camera and share buttons wrap rather
/// than run past its edge.
#[test]
fn the_dock_keeps_its_buttons_inside_it_in_a_discord_call() {
    let mut runtime = preview();
    let voice_room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let room = state
            .rooms
            .iter_mut()
            .find(|r| r.voice)
            .expect("preview has a voice channel");
        let room = Arc::make_mut(room);
        room.network = icebreak_model::network::Network::Discord;
        // The dock knows a Discord call by its room's id.
        let prefix = icebreak_model::network::DISCORD.prefix.unwrap_or_default();
        room.id = format!("{prefix}{}", room.id);
        room.id.clone()
    };
    runtime
        .state
        .dispatch(Action::RequestJoinVoice(voice_room.clone()));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().voice.room.as_deref(),
        Some(voice_room.as_str())
    );
    runtime.state.client.app.state.voice.can_film = true;
    runtime.invalidate();
    for _ in 0..10 {
        runtime.frame(1.0 / 60.0);
    }
    // As a real Discord call, whose status and room line are the longer words.
    {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.discord_mut().signed_in = Some("me".into());
    }
    runtime.invalidate();
    for _ in 0..10 {
        runtime.frame(1.0 / 60.0);
    }

    let rect = |key: &str| {
        runtime
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .map(|e| e.rect)
            .unwrap_or_else(|| panic!("no element {key}"))
    };
    let dock = rect("voice/dock");
    let inside = |inner: [f32; 4]| {
        inner[0] >= dock[0]
            && inner[1] >= dock[1]
            && inner[0] + inner[2] <= dock[0] + dock[2] + 0.5
            && inner[1] + inner[3] <= dock[1] + dock[3] + 0.5
    };
    for key in [
        "voice/status",
        "voice/leave",
        "voice/noise",
        "voice/camera",
        "voice/streamer",
    ] {
        let at = rect(key);
        assert!(inside(at), "{key} {at:?} runs out of the dock {dock:?}");
    }
    let status = rect("voice/status");
    assert!(
        status[2] >= 60.0,
        "the status has room to say what the call is doing: {status:?}"
    );
    // Nothing the dock says is cut with an ellipsis at the default sidebar
    // width: not the state, the time, nor the room's line.
    let dock_path = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("voice/dock"))
        .map(|e| e.path.clone())
        .expect("the dock");
    let elements = runtime.elements();
    let words: Vec<_> = elements
        .iter()
        .filter(|e| e.path.starts_with(&dock_path) && e.text.is_some())
        .collect();
    assert!(words.len() >= 3, "state, room and time: {words:?}");
    let said = |part: &str| {
        words
            .iter()
            .any(|e| e.text.as_deref().is_some_and(|text| text.contains(part)))
    };
    assert!(
        said("Voice connected") && !said("Secure connection"),
        "the state, and nothing that's always so: {words:?}"
    );
    for word in words {
        assert!(
            !word.text_cut,
            "the dock cuts {:?} short at the sidebar's width",
            word.text
        );
    }
    // The dock's icon buttons share their line equally.
    let (camera, streamer) = (rect("voice/camera"), rect("voice/streamer"));
    assert!(
        (camera[2] - streamer[2]).abs() < 1.0 && camera[1] == streamer[1],
        "the dock's buttons are one line of equal ones: {camera:?} {streamer:?}"
    );
    // Mute, deafen and their menus are on the account's card, under the dock.
    let card = rect("sidebar/account");
    for key in [
        "account/mic",
        "account/mic-options",
        "account/headphones",
        "account/headphones-options",
    ] {
        let at = rect(key);
        assert!(
            at[1] >= card[1] && at[1] + at[3] <= card[1] + card[3] + 0.5,
            "{key} {at:?} is on the account card {card:?}"
        );
    }
}

#[test]
fn the_sidebar_opens_voice_chat_without_joining_and_shows_its_limit() {
    let mut rt = preview();
    let state = &mut rt.state.client.app.state;
    let room = Arc::make_mut(state.rooms.iter_mut().find(|room| room.voice).unwrap());
    room.network = icebreak_model::network::Network::Discord;
    room.voice_limit = std::num::NonZeroU8::new(4);
    let id = room.id.clone();
    state.list_changes += 1;
    rt.invalidate();
    let (x, y) = super::settled(&mut rt, &id);
    assert!(rt.find("row/voice-limit").is_some());
    rt.pointer_move(x, y);
    press(&mut rt, "row/chat");
    let state = rt.state.client.state();
    assert_eq!(state.selected.as_ref(), Some(&id));
    assert!(state.voice_chat);
    assert!(!state.voice.active());
}
