//! The composer's Apps button and its launcher.

use std::sync::Arc;

use icebreak_model::chat::CommandIndex;
use icebreak_protocol::chat::{AppsEvent, Event};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::commands::in_discord_channel;
use super::{press, preview};
use crate::window::Window;

/// Two apps with a `ping` each, and one with a command that takes text.
fn index() -> Arc<CommandIndex> {
    let ping = |id: &str, app: &str| {
        serde_json::json!({"id": id, "application_id": app, "version": "1", "type": 1,
            "name": "ping", "description": "Pong", "default_member_permissions": null})
    };
    Arc::new(CommandIndex::parse(
        &serde_json::json!({
            "version": "1",
            "applications": [
                {"id": "500", "name": "Status Bot", "description": "", "icon": null, "flags": "0"},
                {"id": "600", "name": "Other Bot", "description": "", "icon": null, "flags": "0"}
            ],
            "application_commands": [
                ping("501", "500"),
                ping("601", "600"),
                {"id": "502", "application_id": "500", "version": "1", "type": 1,
                 "name": "echo", "description": "Says it back", "default_member_permissions": null,
                 "options": [
                    {"type": 3, "name": "text", "description": "What to say", "required": true}
                 ]}
            ]
        }),
        false,
    ))
}

fn frame(rt: &mut Runtime<Window>) {
    rt.invalidate();
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
}

fn escape(rt: &mut Runtime<Window>) {
    rt.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    rt.frame(1.0 / 60.0);
}

fn answer(rt: &mut Runtime<Window>, room: &str, index: Result<Arc<CommandIndex>, String>) {
    rt.state
        .client
        .app
        .apply(Event::Apps(AppsEvent::CommandIndex {
            room: room.to_owned(),
            index,
        }));
    frame(rt);
}

#[test]
fn the_launcher_lists_apps_and_writes_the_command_chosen() {
    let (mut rt, room) = in_discord_channel();
    press(&mut rt, "composer");
    rt.paste("half a thought");
    frame(&mut rt);

    press(&mut rt, "composer/apps");
    assert!(rt.find("composer/apps-panel").is_some());
    assert!(rt.find("composer/apps-loading").is_some());
    answer(&mut rt, &room, Err("No commands today".into()));
    assert!(rt.find("composer/apps-error").is_some());
    press(&mut rt, "composer/apps-retry");
    frame(&mut rt);
    assert!(rt.find("composer/apps-loading").is_some());
    answer(&mut rt, &room, Ok(index()));
    assert!(rt.find("composer/apps/command/501").is_some());
    assert!(rt.find("composer/apps/command/601").is_some());
    assert!(rt.find("composer/apps-notice").is_some());

    // The search keeps the commands it names.
    press(&mut rt, "composer/apps-search");
    rt.paste("ech");
    frame(&mut rt);
    assert!(rt.find("composer/apps/command/502").is_some());
    assert!(rt.find("composer/apps/command/501").is_none());
    rt.paste("zzz");
    frame(&mut rt);
    assert!(rt.find("composer/apps-empty").is_some());

    // The other app's `ping`, not the first of that name.
    press(&mut rt, "composer/apps");
    assert!(rt.find("composer/apps-panel").is_none(), "closes");
    press(&mut rt, "composer/apps");
    frame(&mut rt);
    press(&mut rt, "composer/apps/command/601");
    frame(&mut rt);
    assert!(rt.find("composer/apps-panel").is_none());
    let draft = rt.state.client.state().command_draft().expect("written");
    assert_eq!(draft.application, "600");
    assert_eq!(rt.state.composer.text, "");

    // Closing the command gives the message back.
    escape(&mut rt);
    escape(&mut rt);
    frame(&mut rt);
    assert!(rt.state.client.state().command_draft().is_none());
    assert_eq!(rt.state.composer.text, "half a thought");

    press(&mut rt, "composer/apps");
    assert!(rt.find("composer/apps-panel").is_some());
    escape(&mut rt);
    escape(&mut rt);
    assert!(rt.find("composer/apps-panel").is_none());
}

#[test]
fn only_a_room_with_commands_offers_apps() {
    let rt = preview();
    assert!(rt.find("composer/emoji-toggle").is_some());
    assert!(rt.find("composer/apps").is_none());
}
