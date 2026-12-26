//! Messages: the right-click menu of a message, who reacted (and who
//! voted), the reaction picker, the timeline's lines around the rows, and
//! what the header's bell and add-friends buttons open.

use crate::message_keys::WindowMessageKeys;
use crate::reactions::WindowReactions;
use crate::timeline_place::WindowTimelinePlace;
use icebreak_app_state::{Action, PickerAction, PlaceAction};
use icebreak_rune_kit::times::WindowTimes2;
use rune::{El, TextEdit, Tx};

use crate::{media_menu, message_menu, reactions, report};
use icebreak_rune_composer::header_popovers;
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    match layer {
        Layer::Dialog if w.client.state().confirm_delete.is_some() => {
            w.dispatch(Action::CancelDelete);
            true
        }
        Layer::Dialog if w.client.state().report.is_some() => {
            report::escape(w);
            true
        }
        Layer::Dialog if w.client.state().add_people.is_some() => {
            w.dispatch(Action::Place(PlaceAction::CloseAddPeople));
            true
        }
        Layer::Dialog if w.client.state().reactions.is_some() => {
            w.dispatch(Action::Picker(PickerAction::CloseReactions));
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
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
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
        w.dispatch(Action::Place(PlaceAction::AddPeopleQuery(query)));
    }
    let day = w.sync_day(tx);
    let stepped = w.sync_keys();
    let moved = w.sync_place(tx);
    w.reactions_pictures();
    let report = report::sync(w);
    let loading = crate::viewer::sync(w, tx);
    gone || day || stepped || moved || report || loading
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    let state = w.client.state();
    // Under the delete prompt, which the report can lead to.
    if let Some(dialog) = &state.report {
        out.push(report::view(w, dialog));
    }
    if let Some(message) = state
        .confirm_delete
        .as_deref()
        .and_then(|item| state.message(item))
    {
        out.push(crate::actions::delete_prompt(w, message));
    }
    if let Some(menu) = &w.areas.messages.menu {
        out.push(message_menu::view(w, menu));
    }
    // The viewer draws the one of its own picture, over itself.
    if let Some(menu) = &w.areas.messages.media
        && w.client.state().viewer.is_none()
    {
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
