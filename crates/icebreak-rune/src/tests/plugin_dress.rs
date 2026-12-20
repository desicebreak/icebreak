//! Headless tests for a plugin's colours and sizes (`ui.colors`,
//! `ui.sizes`): laid over the person's theme, taken off with the plugin, and
//! kept off the screens no plugin may restyle.

#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOnTests;
use rune::Runtime;

use super::{preview, settled};
use crate::window::Window;
use icebreak_rune_kit::look::Look;

fn manifest(ui: &str) -> icebreak_plugins_ui::Manifest {
    super::manifest_json(&format!(
        r##"{{ "api": 1, "id": "com.example.dress", "name": "Dresser",
            "permissions": {{ "capabilities": ["ui.modify"] }}, "ui": {ui} }}"##
    ))
}

fn dressed(ui: &str) -> Runtime<Window> {
    let mut runtime = preview();
    runtime.state.use_plugin_manifests(&[manifest(ui)]);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    runtime
}

fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

#[test]
fn a_plugins_colours_lie_over_the_theme_and_go_with_it() {
    let stock = preview().state.look;
    let mut runtime = dressed(r##"{ "colors": { "accent": "#8a0070", "rail": "#102030" } }"##);
    assert_eq!(
        runtime.state.look.accent,
        rune::Color::srgba(0x8a00_70ff),
        "the accent is the plugin's"
    );
    assert_eq!(runtime.state.look.rail, rune::Color::srgba(0x1020_30ff));
    assert_eq!(
        runtime.state.look.chat, stock.chat,
        "the rest is the theme's"
    );

    // The plugin goes: the person's own look comes back.
    runtime.state.use_plugin_manifests(&[]);
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.look, stock);
}

#[test]
fn a_colour_that_leaves_text_unreadable_is_left_out() {
    let stock = preview().state.look;
    // Text as dark as the chat it's drawn on.
    let runtime = dressed(r##"{ "colors": { "text": "#1e1f24", "accent": "#8a0070" } }"##);
    assert_eq!(
        runtime.state.look.text, stock.text,
        "the text keeps readable"
    );
    assert_eq!(
        runtime.state.look.accent,
        rune::Color::srgba(0x8a00_70ff),
        "the others stay"
    );
}

#[test]
fn the_core_is_told_the_persons_theme_not_the_plugins() {
    let runtime = dressed(r##"{ "colors": { "accent": "#8a0070" } }"##);
    let told = &runtime.state.client.state().theme_colours;
    let accent = told
        .iter()
        .find(|(token, _)| token == "accent")
        .map(|(_, argb)| *argb)
        .expect("the accent is reported");
    assert_ne!(accent, 0xff8a_0070, "the person's own accent");
    assert!(told.iter().any(|(token, _)| token == "on-accent"));
}

#[test]
fn settings_plugins_shows_the_theme_unchanged() {
    use icebreak_rune_settings::settings::Section;
    let stock = preview().state.look;
    let mut runtime = dressed(r##"{ "colors": { "accent": "#8a0070" } }"##);
    assert_ne!(runtime.state.look, stock);
    runtime.state.open_settings_on(Section::Plugins);
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.look, stock, "no plugin restyles its own page");
    runtime.state.settings.open = false;
    runtime.frame(1.0 / 60.0);
    runtime.frame(1.0 / 60.0);
    assert_ne!(runtime.state.look, stock, "and the colours come back");
}

#[test]
fn a_plugins_text_size_sets_messages_type() {
    let runtime = dressed(r#"{ "sizes": { "text-size": 18 } }"#);
    assert_eq!(
        runtime.state.look.size,
        icebreak_rune_kit::look::Chat::new(18)
    );
    assert_ne!(runtime.state.look, Look::default());
}

#[test]
fn a_plugins_sizes_set_the_widths_and_rows() {
    let mut plain = preview();
    let room = plain
        .state
        .lists
        .rows
        .iter()
        .find_map(|row| match row {
            icebreak_rune_kit::lists::Row::Room(room) => Some(room.id.clone()),
            _ => None,
        })
        .expect("a channel row");
    settled(&mut plain, &room);
    let (plain_width, plain_row) = (rect(&plain, "sidebar")[2], rect(&plain, &room)[3]);
    let plain_gap = message_tops(&plain);

    let mut runtime = dressed(
        r#"{ "sizes": { "sidebar-width": 300, "channel-row-height": 44,
             "message-group-gap": 24, "message-gap": 8 } }"#,
    );
    settled(&mut runtime, &room);
    assert_eq!(rect(&runtime, "sidebar")[2], 300.0);
    assert_ne!(plain_width, 300.0);
    assert_eq!(rect(&runtime, &room)[3], 44.0, "a row 44 high");
    assert_ne!(plain_row, 44.0);
    assert_ne!(
        message_tops(&runtime),
        plain_gap,
        "the messages stand apart as the plugin says"
    );
}

/// Where each message row in view starts and how high it is, top to bottom.
fn message_tops(runtime: &Runtime<Window>) -> Vec<(f32, f32)> {
    let items: Vec<String> = runtime
        .state
        .client
        .state()
        .messages
        .iter()
        .map(|message| message.item.clone())
        .collect();
    let mut rows: Vec<(f32, f32)> = runtime
        .elements()
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|key| items.iter().any(|item| item == key))
        })
        .map(|e| (e.rect[1], e.rect[3]))
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows
}

#[test]
fn a_plugins_members_width_sets_the_member_list() {
    let mut runtime = dressed(r#"{ "sizes": { "members-width": 280 } }"#);
    settled(&mut runtime, "members");
    assert_eq!(rect(&runtime, "members")[2], 280.0);
}
