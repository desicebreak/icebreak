//! Calls: the stage, the dock, call details, device and share popups, DM calls and the pop-out.

use crate::call::popout_window::WindowCallPopoutWindow;
use std::{collections::BTreeSet, time::Duration};

use rune::{El, Tx, WakeKey};

use crate::{call, call::Popup};
use icebreak_model::voice::StreamAudio;
use icebreak_rune_kit::layer::Layer;
use icebreak_rune_kit::window::Window;

const CLOCK: WakeKey = WakeKey::new(0x6361_6c6c_636b);
const LEVEL: WakeKey = WakeKey::new(0x6361_6c6c_6c76);

/// True when this area closed something at `layer`.
pub fn escape(w: &mut Window, layer: Layer) -> bool {
    match layer {
        Layer::Menu => {
            if w.areas.calls.popup.is_some() {
                // Escape closes a setting's choices before the menu.
                if !call::popups::share::close_side(w) && w.areas.calls.listing.take().is_none() {
                    call::popups::close(w);
                }
                return true;
            }
            let full = call::stage::full_shown(w);
            if full {
                w.areas.calls.full = false;
            }
            full
        }
        Layer::Dialog | Layer::Overlay => false,
    }
}

/// True when this area changed what the view shows.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let mut changed = false;
    call::dock::time_call(w);
    w.sync_popouts();
    if let Some((_, since)) = w.areas.calls.since {
        let elapsed = since.elapsed();
        let secs = elapsed.as_secs();
        if w.areas.calls.last_call_secs != Some(secs) {
            w.areas.calls.last_call_secs = Some(secs);
            changed = true;
        }
        let wait_ms = 1000u64
            .saturating_sub(u64::from(elapsed.subsec_millis()))
            .max(1);
        tx.wake_after_key(CLOCK, Duration::from_millis(wait_ms));
    } else {
        w.areas.calls.last_call_secs = None;
    }
    let voice = &w.client.state().voice;
    let last = &mut w.areas.calls.last_stream_audio;
    if voice.sharing.is_none() {
        *last = None;
    } else if voice.stream_audio != StreamAudio::Off && last.as_ref() != Some(&voice.stream_audio) {
        *last = Some(voice.stream_audio.clone());
    }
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
    if !w.client.state().voice.active() {
        // The input menu stays as a call ends, without listening on.
        w.areas.calls.meter = None;
    }
    changed |= call::dm::sync(w, tx);
    call::stage::keep_focus(w);
    if w.client.state().voice.active() {
        let rev = w.prefs.revision();
        if w.areas.calls.disabled_video_rev != Some(rev) {
            w.areas.calls.disabled_video_rev = Some(rev);
            let disabled = w
                .prefs
                .value::<BTreeSet<String>>("video_disabled_people")
                .unwrap_or_default();
            if disabled != w.areas.calls.disabled_video {
                w.areas.calls.disabled_video = disabled;
                changed = true;
            }
        }
    } else if w.areas.calls.full {
        w.areas.calls.full = false;
    }
    call::stage::fill_screen(w, tx);
    changed |= call::popups::share::sync(w, tx);
    changed |= call::details::sync(w, tx);
    if let Some(meter) = &w.areas.calls.meter {
        let lit = (meter.level() * 24.0 + 0.5).floor().clamp(0.0, 24.0) as u8;
        let state = Some((lit, meter.failed()));
        if w.areas.calls.last_meter != state {
            w.areas.calls.last_meter = state;
            changed = true;
        }
        tx.wake_after_key(LEVEL, Duration::from_millis(50));
    } else {
        w.areas.calls.last_meter = None;
    }
    changed
}

/// Pushes this area's overlays over the workspace.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    if let Some(card) = call::dm::incoming_card(w) {
        out.push(card);
    }
    call::roster::overlay(w, out);
    call::corner::overlay(w, out);
    if let Some(full) = call::stage_view::full_overlay(w) {
        out.push(full);
    }
    // Over the full-screen stage too, whose stream opens its numbers.
    call::popups::overlay(w, out);
}
