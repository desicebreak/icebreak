//! Headless tests for what plugins change in the window's own interface:
//! buttons on the rail and in the header, rows in a menu, parts hidden.

#[cfg(feature = "plugins")]
use crate::areas::plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use crate::areas::plugins_ui::look::on::WindowPluginsLookOnTests;
use icebreak_core::application::MenuChoice;
use rune::Runtime;

use super::{preview, settled};
use crate::{
    areas::{
        people::menu::{Act, Row},
        plugins_ui::look::PlaceKind,
    },
    window::Window,
};

const PLUGIN: &str = r##"{
    "api": 1, "id": "com.example.t", "name": "Tester",
    "permissions": { "capabilities": ["ui.modify"] },
    "menus": [{ "target": "server", "label": "Wave", "action": "wave" }],
    "rail_items": [{ "label": "Notes", "action": "notes" }],
    "header_buttons": [{ "label": "Summarise", "action": "summarise" }],
    "ui": {
        "menu": [{ "target": "server", "row": "mark-read", "label": "Seen it" }],
        "parts": { "hide": ["timeline.typing", "composer.emoji"] }
    }
}"##;

fn with_plugin(text: &str) -> Runtime<Window> {
    let mut runtime = preview();
    let manifest = super::manifest_json(text);
    runtime.state.use_plugin_manifests(&[manifest]);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

#[test]
fn a_plugins_rail_and_header_buttons_show_named_with_their_plugin() {
    let mut runtime = with_plugin(PLUGIN);
    settled(&mut runtime, "rail/plugin/0");
    settled(&mut runtime, "header/plugin/0");
    let plain = preview();
    assert!(plain.find("rail/plugin/0").is_none());
    assert!(plain.find("header/plugin/0").is_none());
}

#[test]
fn a_plugins_rows_join_a_servers_menu_and_its_edits_apply() {
    let runtime = with_plugin(PLUGIN);
    let server = runtime.state.client.state().servers[0].id.clone();
    let mut rows = vec![
        Row::plain(Act::Place(MenuChoice::MarkRead), "Mark as read"),
        Row::plain(Act::Place(MenuChoice::Mute), "Mute Server"),
    ];
    runtime
        .state
        .plugin_edit_place_rows(PlaceKind::Server, &server, &mut rows);
    let labels: Vec<&str> = rows.iter().map(|row| &*row.label).collect();
    assert_eq!(labels, ["Seen it", "Mute Server", "Wave"]);
    assert_eq!(
        rows[0].subtitle.as_deref(),
        Some("Renamed by the Tester plugin")
    );
    assert_eq!(
        rows[2].subtitle.as_deref(),
        Some("Tester"),
        "whose row it is"
    );
    assert!(rows[2].separated);
    assert_eq!(rows[2].act, Act::Plugin);
    assert!(
        rows[2].key.ends_with(&server.replace("discord:", "")),
        "{}",
        rows[2].key
    );

    // Another kind of place gets none of them.
    let mut rows = vec![Row::plain(Act::Place(MenuChoice::MarkRead), "Mark as read")];
    runtime
        .state
        .plugin_edit_place_rows(PlaceKind::Category, "x", &mut rows);
    assert_eq!(rows.len(), 1);
    assert_eq!(&*rows[0].label, "Mark as read");
}

#[test]
fn hidden_parts_leave_the_composers_and_the_windows_panes() {
    assert!(preview().find("composer/emoji-toggle").is_some());
    let runtime = with_plugin(PLUGIN);
    assert!(
        runtime.find("composer/emoji-toggle").is_none(),
        "the emoji button goes"
    );
    assert!(runtime.find("composer/attach").is_some() || runtime.find("composer").is_some());

    let panes = PLUGIN.replace(
        "\"timeline.typing\", \"composer.emoji\"",
        "\"rail\", \"sidebar\", \"header\", \"members\"",
    );
    let runtime = with_plugin(&panes);
    assert!(runtime.find("rail/list").is_none(), "the rail goes");
    assert!(
        runtime.find("sidebar/rows").is_none(),
        "the channel list goes"
    );
    assert!(
        runtime.find("conversation/name").is_none(),
        "the header goes"
    );
    assert!(runtime.find("composer").is_some(), "the conversation stays");
}
