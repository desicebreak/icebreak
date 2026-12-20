//! Calls: the stage, the dock, call details, device and share popups, DM calls and the pop-out.

use std::{
    collections::{BTreeSet, HashSet},
    time::{Duration, Instant},
};

use icebreak_core::{meter::InputMeter, noise::Suppressor, ring::Ringer};
use rune::{El, Tx, WakeKey};

use super::Layer;
use crate::{
    view::call::{
        self, Popup,
        details::Details,
        popups::{person, share::Share},
        stage::{Focus, Size},
    },
    window::Window,
};

const CLOCK: WakeKey = WakeKey::new(0x6361_6c6c_636b);
const LEVEL: WakeKey = WakeKey::new(0x6361_6c6c_6c76);

/// What this area keeps between frames.
#[derive(Default)]
pub struct Ui {
    /// The popup open from a control, and the device list open in a device
    /// menu.
    pub popup: Option<Popup>,
    pub listing: bool,
    /// The soundboard slider's position while it is being adjusted.
    pub soundboard_volume: Option<u32>,
    /// The microphone's level while the input menu shows it.
    pub meter: Option<InputMeter>,
    /// The share menu's choices, once its sources are listed.
    pub share: Option<Share>,
    /// Someone's volume menu, from a right click on them.
    pub person: Option<person::Menu>,
    /// The DM call whose region picker is open.
    pub region_picker: Option<String>,
    /// Since when the call has been connected, by its room.
    pub since: Option<(String, Instant)>,
    /// The noise suppression the dock's toggle turns back on.
    pub noise_last: Suppressor,
    /// The connection's details, while they show.
    pub details: Details,
    /// The tile shown large, and the tiles shown.
    pub focus: Option<Focus>,
    pub hide_own_camera: bool,
    pub hide_non_video: bool,
    /// The large tile over the whole window, and how much closer it is.
    pub full: bool,
    pub zoom: f32,
    /// The voice channels whose strip of members under a large tile is
    /// hidden, kept while Icebreak runs.
    pub members_hidden: HashSet<String>,
    /// The tiles popped out of the stage.
    pub popped: Vec<Focus>,
    /// Which of them stay on top of other windows.
    pub on_top: Vec<Focus>,
    /// The window each pops out into.
    pub windows: Vec<(Focus, rune::WindowHandle)>,
    /// The corner's picture: the window's corner it sits in, its width as the
    /// grip left it, and the room the window has for it.
    pub corner_left: bool,
    pub corner_top: bool,
    pub corner_width: Option<f32>,
    pub area: Option<Size>,
    /// Whose camera this account has disabled, by user id.
    pub disabled_video: BTreeSet<String>,
    /// The stage's size as the window last laid it out.
    pub stage_seen: Option<Size>,
    /// A call ringing this account, while it rings, and since when.
    pub ringer: Option<Ringer>,
    pub ring_began: Option<Instant>,
    /// The voice channel in the sidebar the pointer is on, whose people
    /// show on a card.
    pub roster: Option<String>,
}

/// True when this area closed something at `layer`.
pub(super) fn escape(w: &mut Window, layer: Layer) -> bool {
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
pub(super) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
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
pub(super) fn overlays(w: &Window, out: &mut Vec<El>) {
    if let Some(card) = call::dm::incoming_card(w) {
        out.push(card);
    }
    call::popups::overlay(w, out);
    call::popups::person::overlay(w, out);
    call::roster::overlay(w, out);
    call::corner::overlay(w, out);
}
