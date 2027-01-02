//! The author's name over a message. Its display name style's colours show
//! while the pointer is on the message; at rest it keeps the style's font in
//! the author's role colour, or the plain one (`icebreak_rune_kit::person_name`).

use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::{person_name, window::Window};
use rune::El;

/// Whether the message is the one pointed at, stepped on with the keyboard,
/// or whose menu is open.
fn lit(w: &Window, item: &str) -> bool {
    let ui = &w.areas.messages;
    ui.hovered.as_ref().is_some_and(|(over, _)| over == item)
        || ui.menu.as_ref().is_some_and(|menu| menu.item == item)
        || super::message_keys::keyed(w, item)
}

pub(super) fn view(w: &Window, message: &ChatMessage) -> El {
    let look = &w.look;
    let ink = message
        .color
        .map_or(look.text, |color| look.name(color, look.chat));
    let style = message.style.as_deref().filter(|_| w.prefs.name_styles());
    let lit = (style.is_some() && lit(w, &message.item)).then_some(look.chat);
    person_name::view(look, &message.author, style, w.look.size.name(), ink, lit).truncate()
}
