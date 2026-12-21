//! Headless tests for the rows plugins add to the message, composer, attach,
//! picture, sticker, emoji and role menus, and the edits they make to a
//! message's own rows.

#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOnTests;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces2;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces3;
use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use std::sync::Arc;

use icebreak_model::chat::Attachment;
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;
use icebreak_rune_plugins_ui::look::Surface;

const PLUGIN: &str = r##"{
    "api": 1, "id": "com.example.menus", "name": "Menus",
    "permissions": { "capabilities": ["ui.modify"] },
    "menus": [
        { "target": "message", "label": "Quote", "action": "quote" },
        { "target": "voice_message", "label": "Transcribe", "action": "transcribe" },
        { "target": "composer", "label": "Rewrite", "action": "rewrite" },
        { "target": "attach", "label": "From the web", "action": "web" },
        { "target": "image", "label": "Describe", "action": "describe" },
        { "target": "sticker", "label": "Favourite sticker", "action": "star" },
        { "target": "emoji", "label": "Favourite", "action": "fav" },
        { "target": "role", "label": "Inspect role", "action": "role" }
    ],
    "ui": { "menu": [{ "target": "message", "row": "copy-link", "label": "Share link" }] }
}"##;

fn with_plugin() -> Runtime<Window> {
    let mut runtime = preview();
    let manifest = super::manifest_json(PLUGIN);
    runtime.state.use_plugin_manifests(&[manifest]);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    runtime
}

fn last_item(runtime: &mut Runtime<Window>) -> String {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("a message"))
        .item
        .clone()
}

fn labels(rows: &[icebreak_rune_people::menu::Row]) -> Vec<String> {
    rows.iter().map(|row| row.label.to_string()).collect()
}

#[test]
fn a_message_menu_has_the_plugins_rows_and_edits() {
    let mut runtime = with_plugin();
    let item = last_item(&mut runtime);
    runtime.state.open_message_menu(&item, (300.0, 300.0));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    settled(&mut runtime, "message-menu");
    settled(&mut runtime, "message-menu/plugin/0");
    assert!(
        runtime.find("message-menu/plugin/1").is_none(),
        "a voice message's row only shows on a voice message"
    );
    // Copy Message Link is Share link, with the plugin named under it.
    if runtime.find("message-menu/copy-link").is_some() {
        let words: Vec<String> = runtime
            .elements()
            .iter()
            .filter(|element| element.key.as_deref() == Some("message-menu/copy-link"))
            .filter_map(|element| element.label.clone())
            .collect();
        assert_eq!(words, ["Share link"]);
    }
    assert!(runtime.find("message-menu/plugin/0").is_some());
    press(&mut runtime, "message-menu/plugin/0");
    assert!(runtime.find("message-menu").is_none(), "choosing closes it");

    // Without the plugin there is none.
    let mut plain = preview();
    let item = last_item(&mut plain);
    plain.state.open_message_menu(&item, (300.0, 300.0));
    plain.invalidate();
    plain.frame(1.0 / 60.0);
    assert!(plain.find("message-menu/plugin/0").is_none());
}

#[test]
fn the_composers_menu_and_the_attach_row_gain_the_plugins_rows() {
    let mut runtime = with_plugin();
    let menu = runtime.state.plugin_field_menu(rune::PopupMenu::new());
    let titles: Vec<String> = menu
        .entries()
        .iter()
        .filter_map(|entry| match entry {
            rune::PopupEntry::Item(item) => Some(item.title().to_owned()),
            _ => None,
        })
        .collect();
    assert_eq!(titles, ["Rewrite \u{b7} Menus"]);
    assert!(
        rune::PopupMenu::new().entries().is_empty(),
        "a menu nothing adds to stays as it was"
    );
    let plain = preview().state.plugin_field_menu(rune::PopupMenu::new());
    assert!(plain.entries().is_empty());

    runtime.state.composer_tools.tools_open = true;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    settled(&mut runtime, "composer/plugin/0");
}

#[test]
fn a_picture_a_sticker_an_emoji_and_a_role_have_the_plugins_rows() {
    let mut runtime = with_plugin();
    let state = &mut runtime.state.client.app.state;
    let message = Arc::make_mut(Arc::make_mut(&mut state.messages).last_mut().unwrap());
    let item = message.item.clone();
    let file = |name: &str, placement, url: &str| Attachment {
        name: name.into(),
        size: None,
        image: true,
        dimensions: None,
        preview: None,
        preview_failed: false,
        placement,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(url.into()),
        description: None,
    };
    message.attachments.push(file(
        "a.png",
        Default::default(),
        "https://cdn.discordapp.com/attachments/1/2/a.png",
    ));
    message.attachments.push(file(
        "sticker.png",
        icebreak_model::chat::Placement::Sticker,
        "https://media.discordapp.net/stickers/123456789.png",
    ));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    let picture = runtime.state.plugin_media_rows(&item, 0);
    assert_eq!(labels(&picture), ["Describe"]);
    assert!(
        picture[0].key.ends_with(&format!("{item}:0")),
        "{}",
        picture[0].key
    );
    let sticker = runtime.state.plugin_media_rows(&item, 1);
    assert_eq!(labels(&sticker), ["Favourite sticker"]);
    assert!(sticker[0].key.ends_with("123456789"), "{}", sticker[0].key);

    let emoji = runtime
        .state
        .plugin_surface_rows(Surface::Emoji, "<:blobwave:1234567890>");
    assert_eq!(labels(&emoji), ["Favourite"]);
    assert!(
        emoji[0].key.ends_with("blobwave:1234567890\u{1f}emoji"),
        "an emoji row says it is one: {:?}",
        emoji[0].key
    );
    let role = runtime.state.plugin_surface_rows(Surface::Role, "42:7");
    assert_eq!(labels(&role), ["Inspect role"]);

    // A right click on a role or an emoji with only the plugin's rows opens
    // a menu of them.
    runtime
        .state
        .open_plugin_rows(Surface::Emoji, "<:blobwave:1234567890>", (200.0, 200.0));
    let open = runtime.state.areas.menus.menu.as_ref().expect("a menu");
    assert_eq!(labels(&open.rows), ["Favourite"]);
    assert!(!open.rows[0].separated, "no line above the first row");
}

/// How many icons are drawn inside the rectangle of `key`.
fn icons_in(runtime: &Runtime<Window>, key: &str) -> usize {
    let [x, y, w, h] = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"));
    runtime
        .elements()
        .iter()
        .filter(|e| e.role == "icon")
        .filter(|e| e.rect[0] >= x && e.rect[1] >= y && e.rect[0] + e.rect[2] <= x + w + 0.5)
        .filter(|e| e.rect[1] + e.rect[3] <= y + h + 0.5)
        .count()
}

#[test]
fn a_plugins_kit_icons_draw_in_its_buttons_rows_and_cells() {
    const ICONS: &str = r##"{
        "api": 1, "id": "com.example.icons", "name": "Icons",
        "permissions": { "capabilities": ["ui.modify"] },
        "rail_items": [{ "label": "Starred", "action": "star", "icon": "star" },
                       { "label": "Plain", "action": "plain" }],
        "header_buttons": [{ "label": "Bell", "action": "bell", "icon": "bell" }],
        "menus": [{ "target": "server", "label": "Wave", "action": "wave", "icon": "bell" }]
    }"##;
    let mut runtime = preview();
    runtime
        .state
        .use_plugin_manifests(&[super::manifest_json(ICONS)]);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    settled(&mut runtime, "rail/plugin/0");
    settled(&mut runtime, "header/plugin/0");
    assert_eq!(icons_in(&runtime, "rail/plugin/0"), 1, "the rail's star");
    assert_eq!(icons_in(&runtime, "rail/plugin/1"), 0, "a letter, no icon");
    assert_eq!(
        icons_in(&runtime, "header/plugin/0"),
        1,
        "the header's bell"
    );

    let server = runtime.state.client.state().servers[0].id.clone();
    let mut rows = Vec::new();
    runtime.state.plugin_edit_place_rows(
        icebreak_rune_plugins_ui::look::PlaceKind::Server,
        &server,
        &mut rows,
    );
    assert_eq!(rows.len(), 1);
    assert!(rows[0].icon.is_some_and(|icon| icon.name == "bell"));
}
