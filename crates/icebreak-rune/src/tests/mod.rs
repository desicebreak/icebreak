//! The window run headless on the core's preview: Rune's `Runtime` lays it
//! out and takes pointer and key input as a person's, with no display.

use icebreak_rune_nav::peek::WindowPeek;
use std::sync::Arc;

use icebreak_app_state::Action;
use icebreak_protocol::runtime::BackgroundRuntime;
use rune::{App, Env, Key, KeyEvent, Mods, Runtime};

mod animate_kinds;
mod app_cards;
mod apply;
mod arrange;
mod banners;
mod call_large;
mod call_video;
mod calls_pop;
mod calls_popups;
mod channel_settings;
mod chrome_composer;
mod chrome_emoji;
mod chrome_more;
mod clipboard;
mod code_blocks;
mod commands;
mod ctrl_chords;
mod desktop;
mod desktop_parity;
mod dm_list;
mod emoji_cards;
mod forwards;
mod friends_page;
mod gif_star;
mod interactions;
mod keeps_place;
mod keybinds;
mod launcher;
mod link_dialogs;
mod media;
mod memory;
mod menus_place;
mod message_day;
mod message_hover;
mod message_keys;
mod message_lines;
mod message_prefs;
mod message_shift;
mod messages;
mod mobile_calls;
mod mobile_fit;
mod mobile_nav;
mod mobile_pages;
mod mobile_pull;
mod mobile_settings;
mod mobile_sheets;
mod mobile_signin;
mod mobile_touch;
mod mobile_typing;
mod motion;
mod name_fonts;
mod peek;
mod people;
mod permissions;
mod person_menus;
mod phone_background;
mod phone_share;
mod picker;
mod picker_ahead;
mod picker_playing;
#[cfg(feature = "plugins")]
mod plugin_column;
#[cfg(feature = "plugins")]
mod plugin_dress;
#[cfg(feature = "plugins")]
mod plugin_fold;
mod plugin_look;
#[cfg(feature = "plugins")]
mod plugin_menus;
#[cfg(feature = "plugins")]
mod plugin_rows;
#[cfg(feature = "plugins")]
mod plugin_tabs;
#[cfg(feature = "plugins")]
mod plugins;
mod present_pill;
mod profile_account;
mod profile_editor;
mod profile_full;
mod profile_panel;
mod rail;
mod report_speak;
mod rich_messages;
mod saved;
mod search_filters;
mod server_admin;
mod server_menu;
mod server_moderation;
mod server_people;
mod server_profile;
mod server_settings;
mod server_settings_extra;
mod server_settings_managing;
mod server_settings_tiles;
mod servers;
mod servers_a;
mod settings;
mod settings_catalog;
mod settings_frame;
mod share_menu;
mod shortcuts;
mod theme_art;
mod themes;
mod threads;
mod timeline_place;
mod times;
mod title_bar;
mod updates;
mod uploads;
mod viewer_bar;
mod viewer_zoom;
mod voice;

use crate::window::Window;
use crate::window::keys::WindowKeys;
use icebreak_rune_kit::client::Client;

fn preview() -> Runtime<Window> {
    let mut runtime = signed_out();
    press(&mut runtime, "signin/preview");
    runtime
}

/// The preview with its open room on Discord, whose messages are written in
/// Discord's Markdown: a room's network says how its messages are drawn.
fn preview_on_discord() -> Runtime<Window> {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let open = state.selected.clone();
    for room in &mut state.rooms {
        if Some(&room.id) == open.as_ref() {
            let room = Arc::make_mut(room);
            room.network = icebreak_model::network::Network::Discord;
            room.capabilities = room.network.capabilities();
        }
    }
    runtime.invalidate();
    runtime
}

fn signed_out() -> Runtime<Window> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root =
        std::env::temp_dir().join(format!("icebreak-rune-tests-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    signed_out_in(root)
}

fn signed_out_in(root: std::path::PathBuf) -> Runtime<Window> {
    let runtime = Arc::new(BackgroundRuntime::new().expect("a Tokio runtime"));
    let client = Client::new(runtime, root);
    let spec = crate::app_spec();
    let mut runtime = crate::keybinds_heard::hear_keys(App::new(spec))
        .on_modifiers(Window::on_modifiers)
        // As Android hands Back to the window.
        .on_back_gesture(Window::on_back_gesture)
        .init(move || Window::new(client))
        .headless_runtime(
            crate::SIZE,
            Env {
                system_dark: true,
                scale: 1.0,
            },
        );
    runtime.frame(0.0);
    runtime
}

/// Where `key` is once the layout has settled: a virtual row changes its
/// height and the timeline follows the newest message over some frames.
pub(super) fn settled(runtime: &mut Runtime<Window>, key: &str) -> (f32, f32) {
    let mut last = None;
    for frame in 0..90 {
        runtime.frame(1.0 / 60.0);
        let now = runtime.find(key);
        if frame >= 5 && now.is_some() && now == last {
            break;
        }
        last = now;
    }
    runtime
        .find(key)
        .unwrap_or_else(|| panic!("no element {key}"))
}

/// Runs what is moving out, so an element is measured where it ends up.
pub(super) fn at_rest(runtime: &mut Runtime<Window>) {
    for _ in 0..120 {
        runtime.frame(1.0 / 60.0);
        if !runtime.animating() {
            break;
        }
    }
}

fn press(runtime: &mut Runtime<Window>, key: &str) {
    let (x, y) = settled(runtime, key);
    runtime.pointer_move(x, y);
    // Hovering can move what is under the pointer; aim again.
    let (x, y) = settled(runtime, key);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);
}

#[test]
fn the_preview_opens_on_a_conversation() {
    let runtime = preview();
    assert!(runtime.state.client.state().selected.is_some());
    assert!(runtime.find("preview/banner").is_some());
    assert!(runtime.find("composer").is_some(), "the composer shows");
}

#[test]
fn sending_empties_the_composer_and_adds_the_message() {
    let mut runtime = preview();
    let before = runtime.state.client.state().messages.len();
    press(&mut runtime, "composer");
    for letter in "Hello from Rune".chars() {
        runtime.key(KeyEvent {
            key: Key::Text(letter.to_string()),
            mods: Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(runtime.state.client.state().draft(), "Hello from Rune");
    runtime.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
    let state = runtime.state.client.state();
    assert_eq!(state.messages.len(), before + 1, "the message is sent");
    assert_eq!(
        state.messages.last().map(|m| m.body.as_str()),
        Some("Hello from Rune")
    );
    assert_eq!(state.draft(), "", "the draft goes with it");
    assert_eq!(runtime.state.composer.text, "", "and the composer is empty");
}

#[test]
fn another_room_shows_its_own_draft() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    runtime.paste("kept here");
    runtime.frame(1.0 / 60.0);
    let state = runtime.state.client.state();
    let first = state.selected.clone().expect("a room is open");
    let other = state
        .rooms
        .iter()
        .find(|room| room.id != first && !room.voice)
        .map(|room| room.id.clone())
        .expect("another room");
    runtime.state.dispatch(Action::SelectRoom(other));
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.composer.text, "",
        "the other room's draft is empty"
    );
    runtime.state.dispatch(Action::SelectRoom(first));
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.composer.text, "kept here");
}

#[test]
fn entering_preview_discards_the_pasted_token() {
    use icebreak_model::network::Network;
    let mut runtime = signed_out();
    if runtime.find("signin/network/discord").is_some() {
        press(&mut runtime, "signin/network/discord");
    }
    press(&mut runtime, "signin/use-token");
    press(&mut runtime, "signin/token");
    runtime.paste("test-only");
    runtime.frame(1.0 / 60.0);
    let typed = |runtime: &Runtime<Window>| {
        runtime
            .state
            .areas
            .servers
            .sign_in
            .text(Network::Discord, "token")
            .to_owned()
    };
    assert_eq!(typed(&runtime), "test-only");
    press(&mut runtime, "signin/preview");
    assert!(typed(&runtime).is_empty());
    assert!(runtime.find("preview/banner").is_some());
}

#[test]
fn an_attachment_stays_covered_until_pressed_and_is_covered_again_on_room_change() {
    use icebreak_model::chat::Attachment;
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let other = state
        .rooms
        .iter()
        .find(|room| !room.voice && Some(&room.id) != state.selected.as_ref())
        .unwrap()
        .id
        .clone();
    let message = Arc::make_mut(Arc::make_mut(&mut state.messages).last_mut().unwrap());
    let key = format!("spoiler/{}/0", message.item);
    message.attachments.push(Attachment {
        name: "hidden.png".into(),
        size: None,
        image: true,
        dimensions: None,
        preview: None,
        preview_failed: false,
        placement: Default::default(),
        from_embed: false,
        spoiler: true,
        video: false,
        audio: false,
        gif: None,
        url: None,
        description: None,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, &key);
    assert!(runtime.state.revealed.contains(&key));
    assert!(runtime.find(&key).is_none());
    runtime.state.dispatch(Action::SelectRoom(other));
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.revealed.is_empty());
}

#[test]
fn pressing_a_spoiler_reveals_only_that_span() {
    let mut runtime = preview_on_discord();
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(&mut messages[0]);
    message.formatted = true;
    message.spoilers = true;
    message.body = "||one|| and ||two||".into();
    let item = message.item.clone();
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, &icebreak_text::spoiler::link(&item, 0));
    assert!(
        runtime
            .state
            .revealed
            .contains(&icebreak_text::spoiler::link(&item, 0))
    );
    assert_eq!(runtime.state.revealed.len(), 1);
    let elements = runtime.elements();
    assert!(
        elements
            .iter()
            .any(|e| e.text.as_deref() == Some("one and (spoiler)"))
    );
    assert!(
        !elements
            .iter()
            .any(|e| e.text.as_deref().is_some_and(|s| s.contains("two")))
    );
}

pub(super) fn menu(runtime: &mut Runtime<Window>, item: &str) {
    let key = format!("more/{item}");
    let (x, y) = settled(runtime, &key);
    runtime.pointer_move(x, y);
    runtime.frame(1.0 / 60.0);
    press(runtime, &key);
}

#[test]
fn reply_and_edit_leave_the_draft_in_place() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    runtime.paste("draft");
    runtime.frame(1.0 / 60.0);
    let own = runtime
        .state
        .client
        .state()
        .messages
        .iter()
        .find(|m| m.own)
        .unwrap()
        .item
        .clone();
    menu(&mut runtime, &own);
    press(&mut runtime, "message-menu/reply");
    assert!(runtime.state.client.state().compose().is_some());
    menu(&mut runtime, &own);
    press(&mut runtime, "message-menu/edit");
    runtime.state.editor.replace_text("corrected".to_owned());
    press(&mut runtime, "edit/save");
    let state = runtime.state.client.state();
    assert_eq!(state.message(&own).unwrap().body, "corrected");
    assert!(state.compose().is_some());
    assert_eq!(state.draft(), "draft");
    press(&mut runtime, "reply/cancel");
    assert!(runtime.state.client.state().compose().is_none());
}

#[test]
fn deleting_requires_confirmation_and_reactions_toggle() {
    let mut runtime = preview();
    let own = runtime
        .state
        .client
        .state()
        .messages
        .iter()
        .find(|m| m.own)
        .unwrap()
        .item
        .clone();
    menu(&mut runtime, &own);
    press(&mut runtime, "message-menu/add-reaction");
    press(&mut runtime, "picker/emoji/search");
    runtime.paste("thumbsup");
    press(&mut runtime, "picker/emoji/uni/thumbsup");
    assert!(
        runtime
            .state
            .client
            .state()
            .message(&own)
            .unwrap()
            .reactions[0]
            .mine
    );
    press(&mut runtime, &format!("reaction/{own}/👍"));
    assert!(
        runtime
            .state
            .client
            .state()
            .message(&own)
            .unwrap()
            .reactions
            .is_empty()
    );
    menu(&mut runtime, &own);
    press(&mut runtime, "message-menu/delete");
    press(&mut runtime, "delete/cancel");
    assert!(!runtime.state.client.state().message(&own).unwrap().deleted);
    menu(&mut runtime, &own);
    press(&mut runtime, "message-menu/delete");
    press(&mut runtime, "delete/confirm");
    assert!(runtime.state.client.state().message(&own).unwrap().deleted);
}

#[test]
fn masked_links_show_the_real_destination_and_cancel_preserves_the_draft() {
    let mut runtime = preview();
    press(&mut runtime, "composer");
    runtime.paste("draft");
    runtime.frame(1.0 / 60.0);
    let message =
        Arc::make_mut(&mut Arc::make_mut(&mut runtime.state.client.app.state.messages)[0]);
    message.formatted = true;
    message.body = "[example.net](https://example.org/docs)".into();
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(
        &mut runtime,
        &format!(
            "{}example.net/https://example.org/docs",
            icebreak_text::links::LEAVE_AS
        ),
    );
    // The text shows another site than the link goes to: the question says so.
    assert!(runtime.state.leaving.as_deref().is_some_and(|id| {
        icebreak_text::links::masked(id) == Some("https://example.org/docs")
    }));
    assert!(runtime.find("leaving/warning/0").is_some());
    // A dialog over the window: the composer keeps its place behind it.
    assert!(runtime.find("leaving-over/backdrop").is_some());
    assert!(runtime.find("composer").is_some());
    press(&mut runtime, "leaving/cancel");
    assert_eq!(runtime.state.composer.text, "draft");
    assert!(runtime.state.leaving.is_none());
}

#[test]
fn blocked_messages_require_an_explicit_reveal() {
    let mut runtime = preview();
    let message =
        Arc::make_mut(&mut Arc::make_mut(&mut runtime.state.client.app.state.messages)[0]);
    message.blocked = true;
    message.body = "blocked text".into();
    let key = format!("hidden/{}", message.item);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let shown = |runtime: &Runtime<Window>| {
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("blocked text") && !e.exiting)
    };
    assert!(!shown(&runtime));
    press(&mut runtime, &key);
    assert!(shown(&runtime));
}

#[test]
fn an_embed_renders_its_fields_and_its_title_marks_another_site() {
    use icebreak_model::chat::{Embed, EmbedField};
    let mut runtime = preview();
    let message =
        Arc::make_mut(&mut Arc::make_mut(&mut runtime.state.client.app.state.messages)[0]);
    let key = format!("embed/{}/0/title", message.item);
    message.embeds.push(Embed {
        title: "example.net".into(),
        url: "https://example.org/status".into(),
        description: "## Current status\nEverything is **fine**.".into(),
        fields: vec![EmbedField {
            name: "Uptime".into(),
            value: "**99%**".into(),
            inline: true,
        }],
        ..Default::default()
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("99%"))
    );
    press(&mut runtime, &key);
    assert_eq!(
        runtime.state.leaving.as_deref(),
        Some("icebreak:leave-as/example.net/https://example.org/status")
    );
}

#[test]
fn a_linked_channel_mention_selects_its_room() {
    use icebreak_text::mention::{Mentioned, Target};
    let mut runtime = preview_on_discord();
    let state = &mut runtime.state.client.app.state;
    let room = state
        .rooms
        .iter()
        .find(|room| !room.voice && Some(&room.id) != state.selected.as_ref())
        .unwrap()
        .id
        .clone();
    let message = Arc::make_mut(&mut Arc::make_mut(&mut state.messages)[0]);
    message.formatted = true;
    message.body = "See #games".into();
    let target = Target::Channel(room.clone());
    let key = icebreak_text::mention::link(&target);
    message.mentions.push(Mentioned {
        target,
        at: vec![4],
        text: "#games".into(),
        color: None,
    });
    message.marks.push(icebreak_text::rich::Mark {
        at: 4,
        len: 6,
        what: icebreak_text::rich::Marked::Mention(0),
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, &key);
    assert_eq!(runtime.state.client.state().selected.as_ref(), Some(&room));
}

/// A plugin manifest the test wrote as JSON, which is shorter to write
/// inline, read as the TOML Icebreak keeps them in.
#[cfg(feature = "plugins")]
pub(crate) fn manifest_json(json: &str) -> icebreak_plugins_ui::Manifest {
    let value: serde_json::Value = serde_json::from_str(json).expect("JSON");
    let text = toml::to_string(&value).expect("TOML");
    icebreak_plugins_ui::Manifest::parse(&text).expect("a manifest")
}
