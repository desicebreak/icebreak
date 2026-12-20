//! The window's areas being ported from the iced client, each owning its
//! own state and hooking itself once into the Escape chain, the per-frame
//! sync and the overlays over the workspace. A new dialog, menu or popover
//! adds itself in its area's file and nowhere else.

pub mod chrome;
pub mod display;
pub mod titlebar;

use crate::areas::nav::area::rail;
use crate::areas::server_admin::area::{server_admin, servers};
use crate::areas::settings::area::{profile, settings, themes};
use crate::areas::timeline::area::{messages, search};
use icebreak_rune_calls::area::calls;
use icebreak_rune_people::area::menus;

use rune::{El, Tx};

use crate::window::Window;

pub use icebreak_rune_kit::layer::Layer;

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
    changed |= crate::areas::nav::peek::sync(w, tx);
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
    out.extend(crate::areas::nav::peek::view(w));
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
