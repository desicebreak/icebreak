//! Messages: the right-click menu of a message, who reacted (and who
//! voted), the reaction picker, the timeline's lines around the rows, and
//! what the header's bell and add-friends buttons open.

use icebreak_core::application::Action;
use rune::{El, TextEdit, Tx};

use super::Layer;
use crate::{
    view::{header_popovers, media_menu, message_menu, reactions},
    window::Window,
};

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The message menu, while it's open.
    pub menu: Option<message_menu::Menu>,
    /// The menu of a picture or video, while it's open.
    pub media: Option<media_menu::Menu>,
    /// The header bell's popover is open.
    pub bell: bool,
    /// The words selected in the timeline, which the message menu offers to copy.
    pub selected: Option<String>,
    /// The picture viewer's zoom.
    pub zoom: crate::view::viewer_zoom::ViewerZoom,
    /// The day message times were last worked out for.
    pub day: crate::view::times::Day,
    /// Where the keyboard is in the messages.
    pub keys: crate::view::message_keys::Keys,
    /// Messages whose body measured taller than fifteen lines, which fold.
    pub long: std::collections::HashSet<String>,
    /// The friend filter of the add-people dialog.
    pub people: TextEdit,
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    match layer {
        Layer::Dialog if w.client.state().add_people.is_some() => {
            w.dispatch(Action::CloseAddPeople);
            true
        }
        Layer::Dialog if w.client.state().reactions.is_some() => {
            w.dispatch(Action::CloseReactions);
            true
        }
        Layer::Menu => {
            let bell = std::mem::take(&mut w.areas.messages.bell);
            let media = w.areas.messages.media.take().is_some();
            w.areas.messages.menu.take().is_some() || bell || media
        }
        _ => false,
    }
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let state = w.client.state();
    // A menu about a message that is gone, or a room left, closes.
    let gone = w
        .areas
        .messages
        .menu
        .as_ref()
        .is_some_and(|menu| state.message(&menu.item).is_none());
    if gone {
        w.areas.messages.menu = None;
    }
    // The people dialog starts empty each time it opens.
    if state.add_people.is_none() && !w.areas.messages.people.text.is_empty() {
        w.areas.messages.people = TextEdit::default();
    }
    let people = state.add_people.as_ref().map(|picker| picker.query.clone());
    if let Some(query) = people
        && query != w.areas.messages.people.text
    {
        let query = w.areas.messages.people.text.clone();
        w.dispatch(Action::AddPeopleQuery(query));
    }
    let day = w.sync_day(tx);
    let stepped = w.sync_keys();
    w.reactions_pictures();
    gone || day || stepped
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    if let Some(menu) = &w.areas.messages.menu {
        out.push(message_menu::view(w, menu));
    }
    if let Some(menu) = &w.areas.messages.media {
        out.push(media_menu::view(w, menu));
    }
    if w.areas.messages.bell {
        out.push(header_popovers::bell(w));
    }
    if w.client.state().add_people.is_some() {
        out.push(header_popovers::people(w));
    }
    if let Some(window) = &w.client.state().reactions {
        out.push(reactions::view(w, window));
    }
}
