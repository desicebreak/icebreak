//! The Discord gate's meter while Voice shows: for the mic test, with its
//! notches and its playback, and for the gate's sensitivity
//! (`sensitivity.rs`). The meter is read thirty times a second while it
//! runs, and gone once Voice is left; Rune moves what's drawn in between.

use std::time::Duration;

use icebreak_app_state::Action;
pub(super) use icebreak_discord_voice::discord_audio::{AVAILABLE, GateMeter};
use icebreak_model::voice::{Command, Phase};
use icebreak_text::i18n::tr;
use rune::{El, Tx, WakeKey, col, el, row, text};

use super::super::{Section, catalog::Key, form};
use icebreak_rune_kit::{
    look::type_,
    motion,
    widgets::{Kind, small_button},
    window::Window,
};

/// How often the meter is read while it shows.
const METER_EVERY: Duration = Duration::from_millis(33);
const METER: WakeKey = WakeKey::new(0x0073_6574_6761_7465);

fn voice_ready(w: &Window) -> bool {
    matches!(
        w.client.state().voice.phase,
        Phase::Connected | Phase::Reconnecting
    )
}

/// The notches, each as wide as the room between two.
const NOTCHES: usize = 48;
const NOTCH: f32 = 4.0;

/// How fast the level drawn falls, in dB a second: slower than a voice does
/// between two words, so it's read rather than flickers.
const FALLS: f32 = 45.0;

#[derive(Clone, Copy, PartialEq, Eq)]
struct MeterSnapshot {
    /// In tenths of a dB.
    level: i32,
    flags: u8,
}

impl MeterSnapshot {
    fn of(gate: &GateMeter, level: f32, testing: bool) -> Self {
        let flags = u8::from(testing)
            | (u8::from(gate.sending()) << 1)
            | (u8::from(gate.failed()) << 2)
            | (u8::from(testing && gate.playback_failed()) << 3)
            | (u8::from(testing && gate.no_input()) << 4);
        Self {
            level: (level * 10.0).round() as i32,
            flags,
        }
    }
}

thread_local! {
    static LAST_METER: std::cell::Cell<Option<MeterSnapshot>> = const { std::cell::Cell::new(None) };
}

/// The level to draw, `heard` now and `shown` `seconds` ago: it rises at
/// once and falls gently.
fn eased(heard: f32, shown: f32, seconds: f32) -> f32 {
    heard
        .max(shown - FALLS * seconds.clamp(0.0, 1.0))
        .max(-100.0)
}

/// Each frame: the meter runs while Voice shows and wants it, the mic test
/// ends as the call it deafened hears again, and the camera being tried
/// stops once Voice is left. True while something on the page moves.
pub(in crate::settings) fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let showing = w.settings.open && w.settings.section == Section::Voice;
    if !showing {
        LAST_METER.with(|cell| cell.set(None));
        end_test(w);
        let ui = &mut w.areas.settings;
        (ui.meter.level, ui.meter.typing) = (-100.0, false);
        let gone = ui.gate.take().is_some() | ui.camera.take().is_some();
        ui.camera_frame = None;
        ui.camera_note.clear();
        return gone;
    }
    call_changed(w);
    meter_gate(w);
    super::sensitivity::sync(w);
    let mut changed = super::video::take_frame(w);
    let ui = &mut w.areas.settings;
    if let Some(gate) = ui.gate.as_ref() {
        tx.wake_after_key(METER, METER_EVERY);
        let now = tx.clock();
        let meter = &mut ui.meter;
        meter.level = eased(gate.level(), meter.level, (now - meter.at) as f32);
        meter.at = now;
        let snapshot = MeterSnapshot::of(gate, meter.level, ui.mic_test.testing);
        let moved = LAST_METER.with(|cell| cell.replace(Some(snapshot)) != Some(snapshot));
        changed |= moved;
    } else {
        ui.meter.level = -100.0;
    }
    if ui.gate.is_none() && LAST_METER.with(|cell| cell.replace(None).is_some()) {
        changed = true;
    }
    changed
}

/// The meter runs for the mic test, and for the gate's slider while voice
/// activity sends a processed microphone.
fn meter_gate(w: &mut Window) {
    let voice = &w.prefs.voice;
    let slider = super::linked(w) && !voice.push_to_talk() && voice.voice_modules.processed();
    let wanted = slider || w.areas.settings.mic_test.testing;
    let testing = w.areas.settings.mic_test.testing;
    match (wanted, w.areas.settings.gate.is_some()) {
        // Only the test asks for the microphone; the meter alone waits for
        // the permission to be there.
        (true, false) if testing || w.around.desktop().microphone_allowed() => {
            let state = &w.client.state().voice;
            let meter = GateMeter::start(
                state.microphone.as_deref(),
                state.speaker.as_deref(),
                w.areas.settings.mic_test.testing,
            );
            w.areas.settings.gate = Some(meter);
        }
        (false, true) => w.areas.settings.gate = None,
        _ => {}
    }
}

/// A device was chosen: the meter follows the microphone, the test the
/// speakers too, and the camera being tried the camera.
pub(super) fn device_changed(w: &mut Window, prefix: &str, _tx: &mut Tx) {
    let ui = &mut w.areas.settings;
    match prefix {
        "mic" => ui.gate = None,
        "speaker" if ui.mic_test.testing => ui.gate = None,
        "camera" if ui.camera.is_some() => {
            ui.camera = None;
            super::video::test_camera(w);
        }
        _ => {}
    }
}

/// Starts the mic test, as Discord's does: a connected call is deafened
/// (and so muted) while it runs, unless it already is.
fn start_test(w: &mut Window) {
    w.with_microphone(begin_test);
}

fn begin_test(w: &mut Window) {
    let ready = voice_ready(w);
    let deafened = w.client.state().voice.deafened;
    let test = &mut w.areas.settings.mic_test;
    test.saw = (ready, deafened);
    test.testing = true;
    if ready && !deafened {
        test.deafened = true;
        w.dispatch(Action::Voice(Command::Deafen(true)));
    }
    // Started again, to play back.
    w.areas.settings.gate = None;
}

/// Ends the mic test, if it runs: the call it deafened hears again.
fn end_test(w: &mut Window) {
    let test = &mut w.areas.settings.mic_test;
    if !std::mem::take(&mut test.testing) {
        return;
    }
    let undeafen = std::mem::take(&mut test.deafened);
    w.areas.settings.gate = None;
    if undeafen && w.client.state().voice.active() {
        w.dispatch(Action::Voice(Command::Deafen(false)));
    }
}

/// Undeafened, or joined undeafened, while the mic test runs: it ends,
/// rather than play the microphone back into a call that hears.
fn call_changed(w: &mut Window) {
    if !w.areas.settings.mic_test.testing {
        return;
    }
    let now = (voice_ready(w), w.client.state().voice.deafened);
    let before = std::mem::replace(&mut w.areas.settings.mic_test.saw, now);
    if now == (true, false) && (before == (true, true) || !before.0) {
        w.areas.settings.mic_test.deafened = false;
        end_test(w);
    }
}

/// The microphone's level as it's drawn, -100 dB with none.
pub(super) fn level(w: &Window) -> f32 {
    w.areas.settings.meter.level
}

/// Notches across the row, lit up to the microphone's level while the test
/// runs.
fn notches(w: &Window) -> El {
    let look = &w.look;
    let wide = NOTCH * (2 * NOTCHES - 1) as f32;
    let shown = if w.areas.settings.mic_test.testing {
        ((level(w) + 100.0) / 100.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let row_of = |ink| {
        row()
            .w(wide)
            .h_full()
            .gap(NOTCH)
            .children((0..NOTCHES).map(|_| el().w(NOTCH).h_full().radius(2.0).fill(ink)))
    };
    el().key("settings/mic-test/meter")
        .w(wide)
        .max_w_full()
        .h(24.0)
        .clip_rounded(0.0)
        .child(el().absolute(0.0, 0.0).h_full().child(row_of(look.hover)))
        .child(
            el().key("settings/mic-test/level")
                .absolute(0.0, 0.0)
                .h_full()
                .animated_width(shown * wide, motion::LEVEL)
                .clip_rounded(0.0)
                .child(row_of(look.accent)),
        )
}

/// Discord's mic test: its button over the notches; while it plays back,
/// what it hears under them.
pub(super) fn mic_test(w: &Window) -> El {
    let look = &w.look;
    let testing = w.areas.settings.mic_test.testing;
    let button = small_button(
        look,
        "settings/mic-test",
        if testing {
            tr("Stop testing")
        } else {
            tr("Let's check")
        },
        Kind::Primary,
        |w| {
            if w.areas.settings.mic_test.testing {
                end_test(w);
            } else {
                start_test(w);
            }
        },
    );
    let mut below = col().w_full().gap(4.0).child(notches(w));
    if !testing {
        if voice_ready(w) {
            below = below.child(form::note(
                w,
                tr("You'll be muted and deafened in your call while you test."),
            ));
        }
    } else {
        let gate = w.areas.settings.gate.as_ref();
        let (said, advice) = match gate {
            None => ("", ""),
            Some(gate) if gate.failed() => (
                tr("Icebreak can't read this microphone."),
                tr("Check that it's connected, or choose another."),
            ),
            Some(gate) if gate.playback_failed() => (
                tr("Icebreak can't play your voice back."),
                tr("Check your speakers, or choose others."),
            ),
            Some(gate) if gate.no_input() => (
                tr("Icebreak isn't detecting any input from your mic."),
                tr("Please check that you've selected the right input device."),
            ),
            Some(_) => (tr("Playing back your beautiful voice"), ""),
        };
        below = below.child(
            text(said)
                .key("settings/mic-test/said")
                .font(type_::SMALL)
                .color(if advice.is_empty() {
                    look.muted
                } else {
                    look.text
                }),
        );
        if !advice.is_empty() {
            below = below.child(text(advice).font(type_::SMALL).color(look.muted));
        }
    }
    form::setting_below(
        w,
        "settings/mic-test-row",
        Key::MicTest,
        Some(button),
        Some(below),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_rises_at_once_and_falls_gently() {
        assert_eq!(eased(-20.0, -60.0, 0.03), -20.0);
        assert_eq!(eased(-90.0, -20.0, 0.1), -24.5);
        assert_eq!(eased(-22.0, -20.0, 0.1), -22.0);
        assert_eq!(eased(-120.0, -99.0, 9.0), -100.0);
    }
}
