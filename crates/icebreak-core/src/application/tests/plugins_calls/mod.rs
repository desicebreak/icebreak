use super::*;
use icebreak_app_plugins::*;
use icebreak_app_plugins::{Action, Effect};
use icebreak_app_state::plugins::state::{Notice, PreSend};
use icebreak_app_state::{Action as AppAction, Compose, Effect as AppEffect};
use icebreak_model::chat::RoomIndex;
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::HostReturn;
use icebreak_plugin_api::hook::Draft;
use icebreak_plugin_api::manifest::CommandOption;
use icebreak_plugin_api::manifest::{CommandDecl, OptionKind};
use icebreak_protocol::chat::{AccountEvent, Command, Event, RoomEvent};
use serde_json::Value;
use std::sync::Arc;

/// An application whose one conversation is open and may take a message.
fn connected() -> Application {
    let mut app = new_application();
    app.apply(Event::Account(AccountEvent::Connected {
        user: "@alice:test".into(),
        trusted: true,
        storage: "test",
    }));
    app.apply(Event::Account(AccountEvent::Sync(true)));
    app.apply(Event::Account(AccountEvent::Rooms(RoomIndex {
        rooms: vec![preview_room("dm", "DM", true, 2)],
        servers: vec![],
    })));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: vec![],
    }));
    app
}

fn sent(effects: &[AppEffect]) -> Option<String> {
    effects.iter().find_map(|effect| match effect {
        AppEffect::Backend(Command::Room(RoomCommand::Send { body, .. })) => Some(body.clone()),
        _ => None,
    })
}

/// A draft as a chain answers with it.
fn draft(body: &str) -> Draft {
    Draft {
        room: "dm".into(),
        body: body.into(),
        reply_to: None,
        attachments: Vec::new(),
        reply_ping: None,
        ..Default::default()
    }
}

/// The text of the edit an effect saves, if one does.
fn edited(effects: &[AppEffect]) -> Option<String> {
    effects.iter().find_map(|effect| match effect {
        AppEffect::Backend(Command::Room(RoomCommand::Edit { body, .. })) => Some(body.clone()),
        _ => None,
    })
}

/// A conversation whose timeline holds `message`, with a Discord account
/// linked behind it.
fn with_message(message: icebreak_model::chat::ChatMessage) -> Application {
    let mut app = connected();
    app.state.discord_user = Some("1".into());
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: vec![Arc::new(message)],
    }));
    app
}

/// A message of the open conversation, as a timeline sends one.
fn a_message(item: &str) -> icebreak_model::chat::ChatMessage {
    icebreak_model::chat::ChatMessage {
        id: item.into(),
        item: item.into(),
        author: "Bob".into(),
        body: "something".into(),
        can_reply: true,
        can_edit: true,
        can_react: true,
        ..Default::default()
    }
}

fn plugin() -> icebreak_plugin_api::PluginId {
    icebreak_plugin_api::PluginId::parse("dev.local.actions").expect("an id")
}

/// A conversation with something unread, and a Discord DM beside it.
fn unread_and_a_discord_dm() -> Application {
    let mut app = new_application();
    app.state.discord_user = Some("1".into());
    app.apply(Event::Account(AccountEvent::Connected {
        user: "@alice:test".into(),
        trusted: true,
        storage: "test",
    }));
    app.apply(Event::Account(AccountEvent::Sync(true)));
    app.apply(Event::Account(AccountEvent::Rooms(
        icebreak_model::chat::RoomIndex {
            rooms: vec![
                icebreak_model::chat::ChatRoom {
                    unread: 3,
                    ..preview_room("dm", "DM", true, 2)
                },
                icebreak_model::chat::ChatRoom {
                    id: "discord:@me:7".into(),
                    network: icebreak_model::network::Network::Discord,
                    person: Some("7".into()),
                    ..preview_room("discord:@me:7", "Sam", true, 2)
                },
            ],
            servers: vec![],
        },
    )));
    app
}

mod changing;
mod dialogs;
mod held_sends;
mod opening;
