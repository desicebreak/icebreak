//! Chrome: the composer's strip and bars, the dialogs and panels around the
//! timeline, search, the activity panel and the server tag card.

use icebreak_core::i18n::tr;
use rune::{El, Tx};

use super::Layer;
use crate::window::Window;

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The draft's formatting preview shows over the composer.
    pub preview: bool,
    labels: bool,
    /// Rooms of the Unreads tab folded to their header.
    pub folded: std::collections::HashSet<String>,
    /// Mark All as Read asks first.
    pub confirm_all: bool,
    /// A room whose notification settings show.
    pub bell: Option<String>,
    /// The Mentions tab's filter shows.
    pub filter_open: bool,
    /// A message whose embeds Remove All Embeds asks about.
    pub suppressing: Option<String>,
    /// Rooms marked read here, with their read mark then: they stay out of
    /// the Unreads tab until Discord's mark moves.
    pub read: std::collections::HashMap<String, Option<String>>,
    /// A server tag whose card shows.
    pub tag: Option<crate::view::chrome::tag_card::Shown>,
    /// The composer's `:name` word and the emoji it suggests.
    pub emoji: crate::view::chrome::emoji_suggest::Suggest,
    /// The link dialogs' server list and the address last copied.
    pub link: crate::view::link_dialogs::LinkUi,
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer == Layer::Dialog && crate::view::friends_extra::dialog_open(w) {
        w.dispatch(icebreak_core::application::Action::CloseAddFriend);
        return true;
    }
    if layer == Layer::Dialog && crate::view::link_dialogs::escape(w) {
        return true;
    }
    let ui = &mut w.areas.chrome;
    match layer {
        Layer::Dialog => {
            if ui.confirm_all {
                ui.confirm_all = false;
                return true;
            }
            if ui.bell.take().is_some() {
                return true;
            }
            if ui.suppressing.take().is_some() {
                return true;
            }
            if ui.tag.take().is_some() {
                return true;
            }
            false
        }
        Layer::Menu if ui.preview => {
            ui.preview = false;
            true
        }
        _ => false,
    }
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, _tx: &mut Tx) -> bool {
    let ui = &mut w.areas.chrome;
    if !ui.labels {
        ui.labels = true;
        // A field's own menu is Rune's; its words are Icebreak's, in the
        // language chosen at the time.
        rune::set_labels(|label| {
            Some(
                match label {
                    rune::Label::Cut => tr("Cut"),
                    rune::Label::Copy => tr("Copy"),
                    rune::Label::Paste => tr("Paste"),
                    rune::Label::SelectAll => tr("Select All"),
                    _ => return None,
                }
                .to_owned(),
            )
        });
    }
    let dialogs = w.sync_link_dialogs();
    w.sync_emoji() | dialogs
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    use crate::view::chrome::unreads;
    if let Some(room) = &w.areas.chrome.bell
        && let Some(bell) = crate::view::chrome::bell::bell(w, room)
    {
        out.push(bell);
    }
    if w.areas.chrome.confirm_all {
        out.push(unreads::confirm_all(w));
    }
    if w.areas.chrome.suppressing.is_some() {
        out.push(crate::view::chrome::dialogs::suppress(w));
    }
    if let Some(shown) = &w.areas.chrome.tag {
        out.push(crate::view::chrome::tag_card::overlay(w, shown));
    }
    out.extend(crate::view::link_dialogs::view(w));
    out.extend(crate::view::friends_extra::dialog(w));
}
