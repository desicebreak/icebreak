//! The composer on a phone (docs/client/writing.md): a phone's width has
//! room for the "+", the field and the emoji. What else the desktop lays beside the field is in the
//! "+" menu.

use icebreak_model::{capability::Capability, chat::ChatRoom};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::i18n::tr;
use rune::{El, Icon};

use crate::picker::{PickerTab, WindowPicker};
use icebreak_rune_kit::{icons, window::Window};
use icebreak_rune_plugins_ui::look::Part;

/// A row of the "+" menu for something the desktop has a button for.
pub(crate) struct Row {
    pub key: &'static str,
    pub label: &'static str,
    pub icon: &'static Icon,
    pub press: fn(&mut Window),
}

/// What follows the field: the emoji.
pub(super) fn buttons(w: &Window, mut input_row: El) -> El {
    if !w.plugin_hides(Part::ComposerEmoji) {
        let open = w.picker.open && w.picker.tab == PickerTab::Emoji;
        input_row = input_row.child(
            super::composer::tool(
                w,
                "composer/emoji-toggle",
                tr("Add an emoji"),
                &icons::SMILE,
                open,
                true,
            )
            .on_press(|w: &mut Window| w.open_picker(PickerTab::Emoji)),
        );
    }
    input_row
}

/// The "+" menu's rows for the open room.
pub(crate) fn rows(w: &Window, room: &ChatRoom) -> Vec<Row> {
    let state = w.client.state();
    let mut rows = Vec::new();
    if state.can_pick_gifs() && !w.plugin_hides(Part::ComposerGif) {
        rows.push(Row {
            key: "composer/gif",
            label: tr("Open GIF picker"),
            icon: &icons::GIF,
            press: |w| w.open_picker(PickerTab::Gifs),
        });
    }
    if state.can_pick_stickers() && !w.plugin_hides(Part::ComposerSticker) {
        rows.push(Row {
            key: "composer/sticker",
            label: tr("Open sticker picker"),
            icon: &icons::STICKER,
            press: |w| w.open_picker(PickerTab::Stickers),
        });
    }
    if room.capabilities.contains(Capability::Commands) {
        rows.push(Row {
            key: "composer/apps",
            label: tr("Apps"),
            icon: &icons::APPS,
            press: crate::app_launcher::press,
        });
    }
    if !w.composer.text.trim().is_empty() && state.command_draft().is_none() {
        let shown = w.areas.chrome.preview;
        rows.push(Row {
            key: "composer/preview-toggle",
            label: if shown {
                tr("Hide preview")
            } else {
                tr("Preview formatting")
            },
            icon: if shown { &icons::EYE_OFF } else { &icons::EYE },
            press: |w| w.areas.chrome.preview = !w.areas.chrome.preview,
        });
    }
    rows
}
