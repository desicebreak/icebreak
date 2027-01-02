//! The menu's rows as the icon buttons of a message's toolbar: a few always,
//! and with Shift held the rest too, each doing what its row does.

use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::{icons, window::Window};
use icebreak_rune_plugins_ui::look::Part;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use rune::{El, Tx, row};

use super::{Act, Row, press, rows};

/// A toolbar button's side.
pub(crate) const SIDE: f32 = 28.0;

/// The buttons the toolbar always has, and with Shift held all the others
/// the menu has rows for, both in the menu's order but for Delete, the last.
pub(crate) fn buttons(w: &Window, message: &ChatMessage, all: bool) -> (Vec<El>, Vec<El>) {
    let editable = message.can_edit;
    let resting = |act: Act| match act {
        Act::AddReaction => crate::actions::can_add_reaction(w, message),
        Act::Edit | Act::Forward => true,
        Act::Reply => !editable && !w.plugin_hides(Part::MessageReply),
        _ => false,
    };
    let (mut always, mut rest) = (Vec::new(), Vec::new());
    let mut entries = rows(w, message);
    entries.sort_by_key(|entry| match entry.act {
        Act::Report => 1,
        Act::Delete => 2,
        _ => 0,
    });
    for entry in entries {
        if resting(entry.act) {
            always.push(button(w, &message.item, entry));
        } else if all {
            rest.push(button(w, &message.item, entry));
        }
    }
    (always, rest)
}

/// An empty toolbar button named `label`, which its tip says too.
pub(crate) fn blank(w: &Window, key: &str, label: &str) -> El {
    row()
        .key(format!("message/toolbar/{key}"))
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(SIDE, SIDE)
        .center()
        .radius(5.0)
        .hover(w.look.active)
}

fn button(w: &Window, item: &str, entry: Row) -> El {
    let look = &w.look;
    let (ink, lit) = if entry.danger {
        (look.danger, look.danger.alpha(0.15))
    } else {
        (look.secondary, look.active)
    };
    let (act, plugin, item) = (entry.act, entry.plugin, item.to_owned());
    blank(w, &entry.key, &entry.label)
        .hover(lit)
        .child(icons::draw(
            entry.icon.unwrap_or(&icons::PLUGINS),
            18.0,
            ink,
        ))
        .on_press(move |w: &mut Window, tx: &mut Tx| press(w, tx, act, &plugin, &item))
}
