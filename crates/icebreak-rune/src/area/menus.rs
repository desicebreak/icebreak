//! Menus: place menus, context menus, the header and its popovers, the switcher, unreads and the timeline's actions.

use rune::{El, Tx};

use super::Layer;
use crate::{view::menu, window::Window};

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The right-click menu that's open.
    pub menu: Option<menu::Menu>,
    /// Text a row chose to copy, which the next sync puts on the clipboard.
    pub copy: Option<String>,
    /// A page a row chose to open in the browser.
    pub open: Option<String>,
    /// Browse Channels' search of the channels' names.
    pub browse_filter: rune::TextEdit,
    /// Where the role card opens, while it's open.
    pub role_at: Option<(f32, f32)>,
    /// A mutual server's card: its id and where it opens.
    pub server_card: Option<(String, (f32, f32))>,
    /// Start call's saved Don't ask again was told to the core.
    told_skip: bool,
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
    // A submenu on a phone is a page of the sheet: Back leaves it first.
    if layer == Layer::Overlay
        && w.compact()
        && let Some(menu) = w.areas.menus.menu.as_mut()
        && menu.sub.take().is_some()
    {
        return true;
    }
    layer == Layer::Overlay
        && (w.areas.menus.menu.take().is_some() || crate::view::info_cards::escape(w))
}

/// True when this area changed what the view shows.
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    if !w.areas.menus.told_skip {
        w.areas.menus.told_skip = true;
        if w.prefs.skip_call_prompt() {
            w.client
                .dispatch(icebreak_core::application::Action::SkipCallPrompt(true));
        }
    }
    if w.client.state().browse.is_none() && !w.areas.menus.browse_filter.text.is_empty() {
        w.areas.menus.browse_filter = rune::TextEdit::new("");
    }
    let ui = &mut w.areas.menus;
    if let Some(text) = ui.copy.take() {
        tx.copy(&text);
    }
    if let Some(url) = ui.open.take()
        && let Err(error) = tx.open_url(&url)
    {
        tracing::warn!(%error, "could not open the page in the browser");
    }
    w.sync_info_cards()
}

/// Pushes this area's overlays over the workspace.
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    crate::view::info_cards::overlays(w, out);
    if let Some(open) = &w.areas.menus.menu {
        out.push(menu::view(w, open));
    }
}
