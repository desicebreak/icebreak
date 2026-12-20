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

#[derive(Default)]
#[allow(dead_code, reason = "an area keeps state once its port needs it")]
pub struct Areas {
    pub calls: calls::Ui,
    pub chrome: chrome::Ui,
    pub display: display::Ui,
    pub menus: menus::Ui,
    pub rail: rail::Ui,
    pub messages: messages::Ui,
    pub profile: profile::Ui,
    pub search: search::Ui,
    pub server_admin: server_admin::Ui,
    pub servers: servers::Ui,
    pub settings: settings::Ui,
    pub themes: themes::Ui,
    pub titlebar: titlebar::Ui,
}

impl Window {
    /// True when an area closed something at `layer`.
    pub(crate) fn areas_escape(&mut self, layer: Layer) -> bool {
        calls::escape(self, layer)
            || chrome::escape(self, layer)
            || display::escape(self, layer)
            || menus::escape(self, layer)
            || rail::escape(self, layer)
            || messages::escape(self, layer)
            || profile::escape(self, layer)
            || search::escape(self, layer)
            || server_admin::escape(self, layer)
            || servers::escape(self, layer)
            || settings::escape(self, layer)
            || themes::escape(self, layer)
    }

    /// Each frame, after the backend's events: true when an area changed
    /// what the view shows.
    pub(crate) fn areas_sync(&mut self, tx: &mut Tx) -> bool {
        let mut changed = calls::sync(self, tx);
        changed |= chrome::sync(self, tx);
        changed |= display::sync(self, tx);
        changed |= menus::sync(self, tx);
        changed |= rail::sync(self, tx);
        changed |= messages::sync(self, tx);
        changed |= profile::sync(self, tx);
        changed |= search::sync(self, tx);
        changed |= server_admin::sync(self, tx);
        changed |= servers::sync(self, tx);
        changed |= settings::sync(self, tx);
        changed |= themes::sync(self, tx);
        changed
    }

    /// The areas' overlays, bottom first.
    pub(crate) fn areas_overlays(&self) -> Vec<El> {
        let mut out = Vec::new();
        servers::overlays(self, &mut out);
        server_admin::overlays(self, &mut out);
        profile::overlays(self, &mut out);
        search::overlays(self, &mut out);
        settings::overlays(self, &mut out);
        themes::overlays(self, &mut out);
        calls::overlays(self, &mut out);
        chrome::overlays(self, &mut out);
        display::overlays(self, &mut out);
        menus::overlays(self, &mut out);
        rail::overlays(self, &mut out);
        messages::overlays(self, &mut out);
        out
    }
}
