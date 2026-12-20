//! Profiles: the account page, profiles, connected apps, the profile editor, name styles and the status menu.

use rune::{El, TextEdit, Tx};

use super::Layer;
use crate::{
    view::{
        accounts::{self, Accounts},
        device_menu,
        profile_editor::{self, EditorUi},
        profile_full::{self, FullUi},
        settings::{
            account::{self as account_page, UsernameDraft},
            connected_apps::{self, AppsUi},
        },
        status::editor::{self as status_editor, Draft},
    },
    window::Window,
};

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The custom status being written, while the core's dialog is open.
    pub status: Option<Draft>,
    pub status_text: TextEdit,
    /// Manage Accounts' Add Account step.
    pub accounts: Accounts,
    /// Settings' "Change your username" dialog.
    pub username: Option<UsernameDraft>,
    pub username_text: TextEdit,
    pub password_text: TextEdit,
    /// The account footer's input (true) or output device menu.
    pub device_menu: Option<bool>,
    /// Settings' Connected Apps.
    pub apps: AppsUi,
    /// The profile editor: its fields, its card and the name style window.
    pub editor: EditorUi,
    /// The full profile: its tab, search and the card's More actions.
    pub full: FullUi,
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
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
pub(super) fn sync(w: &mut Window, _tx: &mut Tx) -> bool {
    let mut changed = status_editor::sync(w);
    changed |= accounts::sync(w);
    changed |= account_page::sync(w);
    changed |= connected_apps::sync(w);
    changed |= profile_editor::sync(w);
    changed |= profile_full::sync(w);
    changed
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    profile_editor::overlays(w, out);
    profile_full::overlays(w, out);
    out.extend(accounts::dialog(w));
    out.extend(status_editor::dialog(w));
    out.extend(account_page::username_dialog(w));
    out.extend(device_menu::overlay(w));
}
