//! Chrome: the composer's strip and bars, the dialogs and panels around the
//! timeline, search, the activity panel and the server tag card.

use icebreak_rune_composer::chrome::emoji_suggest::WindowChromeEmojiSuggest;
use icebreak_rune_composer::link_dialogs::WindowLinkDialogs;
use icebreak_text::i18n::tr;
use rune::{El, Tx};

use crate::window::Window;
use icebreak_rune_kit::layer::Layer;

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    if layer == Layer::Dialog && icebreak_rune_people::friends_extra::dialog_open(w) {
        w.dispatch(icebreak_app_state::Action::Settings(
            icebreak_app_state::SettingsAction::CloseAddFriend,
        ));
        return true;
    }
    if layer == Layer::Dialog && icebreak_rune_composer::link_dialogs::escape(w) {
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
    use icebreak_rune_nav::chrome::unreads;
    if let Some(room) = &w.areas.chrome.bell
        && let Some(bell) = icebreak_rune_nav::chrome::bell::bell(w, room)
    {
        out.push(bell);
    }
    if w.areas.chrome.confirm_all {
        out.push(unreads::confirm_all(w));
    }
    if w.areas.chrome.suppressing.is_some() {
        out.push(icebreak_rune_kit::chrome::dialogs::suppress(w));
    }
    if let Some(shown) = &w.areas.chrome.tag {
        out.push(icebreak_rune_kit::chrome::tag_card::overlay(w, shown));
    }
    out.extend(icebreak_rune_composer::link_dialogs::view(w));
    out.extend(icebreak_rune_people::friends_extra::dialog(w));
}
