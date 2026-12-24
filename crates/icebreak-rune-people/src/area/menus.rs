//! Menus: place menus, context menus, the header and its popovers, the switcher, unreads and the timeline's actions.

use icebreak_rune_kit::info_cards::WindowInfoCards;
use rune::{El, Tx};

use crate::menu;
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    // A submenu on a phone is a page of the sheet: Back leaves it first.
    if layer == Layer::Overlay
        && w.compact()
        && let Some(menu) = w.areas.menus.menu.as_mut()
        && menu.sub.take().is_some()
    {
        return true;
    }
    layer == Layer::Overlay
        && (w.areas.menus.menu.take().is_some() || icebreak_rune_kit::info_cards::escape(w))
}

/// True when this area changed what the view shows.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    if !w.areas.menus.told_skip {
        w.areas.menus.told_skip = true;
        if w.prefs.skip_call_prompt() {
            w.client
                .dispatch(icebreak_app_state::Action::SkipCallPrompt(true));
        }
    }
    if w.client.state().browse.is_none() && !w.areas.menus.browse_filter.text.is_empty() {
        w.areas.menus.browse_filter = rune::TextEdit::new("");
    }
    let popover = &mut w.account_ui.popover;
    let mut switching = popover.switching.then_some(());
    let mut changed = popover.pending.settle(&mut switching, tx);
    popover.switching = switching.is_some();
    let ui = &mut w.areas.menus;
    if let Some(menu) = ui.menu.as_mut() {
        changed |= menu.pending.settle(&mut menu.sub, tx);
    }
    if let Some(text) = ui.copy.take() {
        tx.copy(&text);
    }
    if let Some(url) = ui.open.take()
        && let Err(error) = tx.open_url(&url)
    {
        tracing::warn!(%error, "could not open the page in the browser");
    }
    w.sync_info_cards() || changed
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    icebreak_rune_kit::info_cards::overlays(w, out);
    if let Some(open) = &w.areas.menus.menu {
        out.push(menu::view(w, open));
    }
}
