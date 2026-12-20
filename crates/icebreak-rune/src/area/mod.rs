//! The window's areas being ported from the iced client, each owning its
//! own state and hooking itself once into the Escape chain, the per-frame
//! sync and the overlays over the workspace. A new dialog, menu or popover
//! adds itself in its area's file and nowhere else.

pub mod calls;
pub mod chrome;
pub mod display;
pub mod menus;
pub mod messages;
pub mod profile;
pub mod rail;
pub mod search;
pub mod server_admin;
pub mod servers;
pub mod settings;
pub mod themes;
pub mod titlebar;

use rune::{El, Tx};

use crate::window::Window;

/// Where in the Escape chain a hook runs: dialogs before the core's
/// modals, overlays before Settings closes, menus before the composer's
/// states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Dialog,
    Overlay,
    Menu,
}

/// True when an area closed something at `layer`.
pub(crate) fn escape(w: &mut Window, layer: Layer) -> bool {
    calls::escape(w, layer)
        || chrome::escape(w, layer)
        || display::escape(w, layer)
        || menus::escape(w, layer)
        || rail::escape(w, layer)
        || messages::escape(w, layer)
        || profile::escape(w, layer)
        || search::escape(w, layer)
        || server_admin::escape(w, layer)
        || servers::escape(w, layer)
        || settings::escape(w, layer)
        || themes::escape(w, layer)
}

/// Each frame, after the backend's events: true when an area changed
/// what the view shows.
pub(crate) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = calls::sync(w, tx);
    changed |= chrome::sync(w, tx);
    changed |= display::sync(w, tx);
    changed |= menus::sync(w, tx);
    changed |= rail::sync(w, tx);
    changed |= messages::sync(w, tx);
    changed |= profile::sync(w, tx);
    changed |= search::sync(w, tx);
    changed |= server_admin::sync(w, tx);
    changed |= servers::sync(w, tx);
    changed |= settings::sync(w, tx);
    changed |= themes::sync(w, tx);
    changed
}

/// The areas' overlays, bottom first.
pub(crate) fn overlays(w: &Window) -> Vec<El> {
    let mut out = Vec::new();
    servers::overlays(w, &mut out);
    server_admin::overlays(w, &mut out);
    profile::overlays(w, &mut out);
    search::overlays(w, &mut out);
    settings::overlays(w, &mut out);
    themes::overlays(w, &mut out);
    calls::overlays(w, &mut out);
    chrome::overlays(w, &mut out);
    display::overlays(w, &mut out);
    menus::overlays(w, &mut out);
    rail::overlays(w, &mut out);
    messages::overlays(w, &mut out);
    out
}
