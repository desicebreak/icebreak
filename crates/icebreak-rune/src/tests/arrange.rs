//! Dragging channels and categories in the sidebar to move them.

use std::sync::Arc;

use icebreak_app_state::{Action, Navigation, OverlayAction};
use icebreak_discord_api::service::{Snapshot, Status};
use icebreak_discord_proto::{
    marked::{MarkedServer, ServerMarks},
    ready::permission,
};
use icebreak_protocol::chat::{AccountEvent, Event};
use rune::Runtime;

use super::preview;
use crate::window::Window;

/// A Discord server of which user 1, this account, is the owner: #rules
/// outside any category, Talk with #general and #news, Games with #chess.
fn with_server() -> Runtime<Window> {
    let mut runtime = preview();
    let bits = |bits: u64| bits.to_string();
    let server = icebreak_discord_proto::ready::server(&serde_json::json!({
        "id": "10", "owner_id": "1",
        "properties": {"name": "Test"},
        "roles": [
            {"id": "10", "name": "@everyone", "position": 0,
             "permissions": bits(permission::VIEW_CHANNEL | permission::SEND_MESSAGES)},
            {"id": "20", "name": "Mods", "position": 1, "permissions": "0"},
        ],
        "channels": [
            {"id": "5", "type": 0, "name": "rules", "position": 0},
            {"id": "4", "type": 4, "name": "Talk", "position": 0},
            {"id": "11", "type": 0, "name": "general", "position": 1, "parent_id": "4"},
            {"id": "12", "type": 0, "name": "news", "position": 2, "parent_id": "4"},
            {"id": "6", "type": 4, "name": "Games", "position": 1,
             "permission_overwrites": [{"id": "20", "type": 0,
                                        "allow": bits(permission::MANAGE_CHANNELS), "deny": "0"}]},
            {"id": "21", "type": 0, "name": "chess", "position": 3, "parent_id": "6"},
        ],
    }))
    .expect("a server");
    let snapshot = Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer {
            server: Arc::new(server),
            marks: Arc::new(ServerMarks::default()),
        }],
        ..Default::default()
    };
    runtime
        .state
        .client
        .apply(Event::Account(AccountEvent::DiscordSnapshot(Arc::new(
            snapshot,
        ))));
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::Server("discord:10".into()),
        )));
    runtime.invalidate();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    runtime
}

fn centre(runtime: &Runtime<Window>, key: &str) -> (f32, f32) {
    runtime
        .find(key)
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn the_places_are_the_categories_and_channels_in_the_list_order() {
    let runtime = with_server();
    let ids: Vec<&str> = runtime
        .state
        .lists
        .places
        .ids
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(
        ids,
        [
            "discord:10:5",
            "discord:10:4",
            "discord:10:11",
            "discord:10:12",
            "discord:10:6",
            "discord:10:21"
        ]
    );
}

#[test]
fn a_channel_dragged_onto_another_category_asks_about_its_permissions() {
    let mut runtime = with_server();
    let (x, y) = centre(&runtime, "discord:10:5");
    let (_, onto) = centre(&runtime, "discord:10:21");
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    for step in 1..=12 {
        runtime.pointer_move(x, y + (onto - y) * step as f32 / 12.0);
        runtime.frame(1.0 / 60.0);
    }
    assert!(
        runtime.state.areas.server_admin.arranging.is_some(),
        "a drag is on"
    );
    runtime.pointer_up(x, onto);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.state.areas.server_admin.arranging.is_none(),
        "and over"
    );
    let asked = runtime
        .state
        .client
        .state()
        .move_sync
        .as_ref()
        .expect("#rules had no category: it asks about Games's permissions");
    assert_eq!(
        (asked.channel.as_str(), asked.category.as_str()),
        ("rules", "Games")
    );
}
