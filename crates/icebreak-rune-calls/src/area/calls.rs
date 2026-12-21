//! Calls: the stage, the dock, call details, device and share popups, DM calls and the pop-out.

use crate::call::popout_window::WindowCallPopoutWindow;
use std::{collections::BTreeSet, time::Duration};

use rune::{El, Tx, WakeKey};

use crate::{call, call::Popup};
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

const CLOCK: WakeKey = WakeKey::new(0x6361_6c6c_636b);
const LEVEL: WakeKey = WakeKey::new(0x6361_6c6c_6c76);

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    match layer {
        Layer::Menu => {
            if call::popups::person::escape(w) {
                return true;
            }
            if w.areas.calls.popup.is_some() {
                // Escape closes a setting's choices before the menu.
                if !call::popups::share::close_side(w) {
                    call::popups::close(w);
                }
                return true;
            }
            false
        }
        Layer::Dialog | Layer::Overlay => false,
    }
}

/// True when this area changed what the view shows.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = false;
    call::dock::time_call(w);
    w.sync_popouts();
    if w.areas.calls.since.is_some() {
        tx.wake_after_key(CLOCK, Duration::from_secs(1));
        changed = true;
    }
    let voice = &w.client.state().voice;
    if !voice.active()
        && w.areas.calls.popup.is_some()
        && matches!(
            w.areas.calls.popup,
            Some(Popup::Share | Popup::Soundboard | Popup::SoundboardVolume | Popup::MoreOptions)
        )
    {
        call::popups::close(w);
        changed = true;
    }
    changed |= call::dm::sync(w, tx);
    call::stage::keep_focus(w);
    if w.client.state().voice.active() {
        let disabled = w
            .prefs
            .value::<BTreeSet<String>>("video_disabled_people")
            .unwrap_or_default();
        if disabled != w.areas.calls.disabled_video {
            w.areas.calls.disabled_video = disabled;
            changed = true;
        }
    } else if w.areas.calls.full {
        w.areas.calls.full = false;
    }
    changed |= call::popups::share::sync(w, tx);
    changed |= call::details::sync(w, tx);
    if w.areas.calls.meter.is_some() {
        tx.wake_after_key(LEVEL, Duration::from_millis(50));
        changed = true;
    }
    changed
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    if let Some(card) = call::dm::incoming_card(w) {
        out.push(card);
    }
    call::popups::overlay(w, out);
    call::popups::person::overlay(w, out);
    call::roster::overlay(w, out);
    call::corner::overlay(w, out);
    if let Some(full) = call::stage_view::full_overlay(w) {
        out.push(full);
    }
}
