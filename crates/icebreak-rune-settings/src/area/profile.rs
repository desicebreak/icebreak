//! Profiles: the account page, profiles, connected apps, the profile editor, name styles and the status menu.

use rune::{El, Tx};

use crate::{
    accounts,
    settings::{account as account_page, connected_apps},
};
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::{device_menu, window::Window};
use icebreak_rune_people::{
    profile_card, profile_editor, profile_full, status::editor as status_editor,
};

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    match layer {
        Layer::Dialog => {
            profile_full::escape(w)
                || profile_editor::escape(w)
                || account_page::escape(w)
                || status_editor::escape(w)
                || accounts::escape(w)
        }
        Layer::Overlay => false,
        Layer::Menu => device_menu::escape(w),
    }
}

/// True when this area changed what the view shows.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = status_editor::sync(w);
    changed |= accounts::sync(w);
    changed |= account_page::sync(w);
    changed |= connected_apps::sync(w);
    changed |= profile_editor::sync(w);
    changed |= profile_full::sync(w);
    changed |= profile_card::sync(w, tx);
    changed
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    out.extend(profile_card::overlay(w));
    profile_editor::overlays(w, out);
    profile_full::overlays(w, out);
    out.extend(accounts::dialog(w));
    out.extend(status_editor::dialog(w));
    out.extend(account_page::username_dialog(w));
    out.extend(device_menu::overlay(w));
}
