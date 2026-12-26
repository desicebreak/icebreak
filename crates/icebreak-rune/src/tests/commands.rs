//! Headless tests for slash command builder UI and inline voice message playback.

use std::sync::Arc;

use icebreak_app_state::{Action, Navigation, OverlayAction};
use icebreak_model::chat::{CommandIndex, VoiceMessage};
use icebreak_protocol::chat::{AppsEvent, Event, RoomEvent};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

/// Has Discord say the server has the emoji `ids`.
pub(super) fn server_emoji(rt: &mut Runtime<Window>, ids: std::ops::Range<usize>) {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{Channel, Emoji, Server};
    rt.state
        .client
        .app
        .apply(icebreak_core::application::discord_view(Snapshot {
            status: Status::Online,
            user_id: Some("1".into()),
            servers: vec![
                Server {
                    id: "10".into(),
                    name: "Test".into(),
                    owner_id: Some("1".into()),
                    emojis: Arc::new(
                        ids.map(|id| Emoji {
                            id: id.to_string(),
                            name: format!("emoji{id}"),
                            available: true,
                            ..Default::default()
                        })
                        .collect(),
                    ),
                    text_channels: vec![Channel {
                        id: "21".into(),
                        name: "general".into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }
                .into(),
            ],
            ..Default::default()
        }));
}

pub(super) fn in_discord_channel() -> (Runtime<Window>, String) {
    let mut rt = preview();
    let room = "discord:10:21".to_owned();
    rt.state.client.app.state.primary_mut().signed_in = Some("1".into());
    rt.state.client.app.state.preview = false;
    rt.state.client.app.state.busy = false;
    rt.state.client.app.state.room_ready = true;
    server_emoji(&mut rt, 30..32);
    rt.state
        .client
        .app
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server("discord:10".into()),
        )));
    rt.state
        .client
        .app
        .dispatch(Action::SelectRoom(room.clone()));
    rt.state.client.app.apply(Event::Room(RoomEvent::Timeline {
        room: room.clone(),
        messages: vec![],
    }));
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    (rt, room)
}

#[test]
fn slash_commands_list_picks_cycles_options_and_cancels() {
    let (mut rt, room) = in_discord_channel();
    press(&mut rt, "composer");
    rt.paste("/");
    rt.frame(1.0 / 60.0);
    rt.state.client.app.apply(Event::Apps(AppsEvent::CommandIndex {
        room,
        index: Ok(Arc::new(CommandIndex::parse(
            &serde_json::json!({
                "version": "1",
                "applications": [
                    {"id": "500", "name": "Status Bot", "description": "", "icon": null, "flags": "0"}
                ],
                "application_commands": [
                    {"id": "502", "application_id": "500", "version": "1", "type": 1,
                     "name": "echo", "description": "Says it back", "default_member_permissions": null,
                     "options": [
                        {"type": 3, "name": "text", "description": "What to say", "required": true},
                        {"type": 4, "name": "times", "description": "How often", "min_value": 1, "max_value": 5}
                     ]}
                ]
            }),
            false,
        ))),
    }));
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    assert!(rt.find("commands/list").is_some());
    assert!(rt.find("commands/row/0").is_some());

    press(&mut rt, "commands/row/0");
    assert!(rt.find("commands/pills").is_some());
    assert_eq!(
        rt.state.client.state().command_draft().map(|d| d.focused),
        Some(0)
    );

    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.client.state().command_draft().map(|d| d.focused),
        Some(1)
    );

    rt.key(KeyEvent {
        key: Key::Tab,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    rt.frame(1.0 / 60.0);
    assert_eq!(
        rt.state.client.state().command_draft().map(|d| d.focused),
        Some(0)
    );

    // The focused composer lets go of focus first; the second Escape reaches on_key.
    for _ in 0..2 {
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.client.state().command_draft().is_none());
    assert!(rt.find("commands/pills").is_none());
}

#[test]
fn voice_message_card_renders_and_controls_playback() {
    let mut rt = preview();
    let messages = Arc::make_mut(&mut rt.state.client.app.state.messages);
    let message = Arc::make_mut(&mut messages[0]);
    let item = message.item.clone();
    message.voice = Some(VoiceMessage {
        duration_ms: 12_000,
        waveform: vec![40, 120, 220, 90, 180].into(),
    });
    rt.invalidate();
    rt.frame(1.0 / 60.0);

    assert!(rt.find(&format!("voice-msg/{item}")).is_some());
    press(&mut rt, &format!("voice-msg/toggle/{item}"));
    assert_eq!(
        rt.state
            .client
            .state()
            .voice_message
            .as_ref()
            .map(|p| p.item.as_str()),
        Some(item.as_str())
    );

    press(&mut rt, &format!("voice-msg/speed/{item}"));
    assert!((rt.state.client.state().voice_tuning.speed - 1.5).abs() < 0.05);

    press(&mut rt, &format!("voice-msg/mute/{item}"));
    assert!(rt.state.client.state().voice_tuning.muted);

    press(&mut rt, &format!("voice-msg/bar/{item}/14"));
    let pos = rt
        .state
        .client
        .state()
        .voice_message
        .as_ref()
        .map(|p| p.position_ms)
        .unwrap_or(0);
    assert!(pos > 0);
}
