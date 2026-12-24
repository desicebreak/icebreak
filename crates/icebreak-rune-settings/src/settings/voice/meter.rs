//! The Discord gate's meter while Voice shows: the mic test's notches and
//! its playback, and the gate's sensitivity over the microphone's level.
//! The meter is read as the page is drawn, twenty times a second while it
//! runs, and gone once Voice is left.

use std::time::Duration;

use icebreak_app_state::Action;
use icebreak_audio::noise::DEFAULT_SENSITIVITY;
use icebreak_discord_voice::discord_audio::{AVAILABLE, GateMeter};
use icebreak_model::voice::{Command, Phase};
use icebreak_text::i18n::tr;
use rune::{El, Tx, WakeKey, col, el, row, text};

use super::super::{Section, catalog::Key, form};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

/// How often the meter is drawn anew while it shows.
const METER_EVERY: Duration = Duration::from_millis(50);
const METER: WakeKey = WakeKey::new(0x0073_6574_6761_7465);

fn voice_ready(w: &Window) -> bool {
    matches!(
        w.client.state().voice.phase,
        Phase::Connected | Phase::Reconnecting
    )
}

const NOTCH_COUNT: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq)]
struct MeterSnapshot {
    notches: u8,
    bar: u8,
    flags: u8,
}

impl MeterSnapshot {
    fn of(gate: &GateMeter, testing: bool) -> Self {
        let db = gate.level().max(-100.0);
        let notch_level = ((db + 100.0) / 100.0).clamp(0.0, 1.0);
        let notches = (0..NOTCH_COUNT)
            .filter(|&at| (at as f32 + 0.5) / NOTCH_COUNT as f32 <= notch_level)
            .count() as u8;
        let bar_level = ((db + 80.0) / 80.0).clamp(0.0, 1.0);
        let bar = (bar_level * 200.0).round() as u8;
        let flags = u8::from(testing)
            | (u8::from(gate.sending()) << 1)
            | (u8::from(gate.failed()) << 2)
            | (u8::from(testing && gate.playback_failed()) << 3)
            | (u8::from(testing && gate.no_input()) << 4);
        Self {
            notches,
            bar,
            flags,
        }
    }
}

thread_local! {
    static LAST_METER: std::cell::Cell<Option<MeterSnapshot>> = const { std::cell::Cell::new(None) };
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
        let gone = ui.gate.take().is_some() | ui.camera.take().is_some();
        ui.camera_frame = None;
        ui.camera_note.clear();
        return gone;
    }
    call_changed(w);
    meter_gate(w);
    let mut changed = super::video::take_frame(w);
    if let Some(gate) = w.areas.settings.gate.as_ref() {
        tx.wake_after_key(METER, METER_EVERY);
        let snapshot = MeterSnapshot::of(gate, w.areas.settings.mic_test.testing);
        let moved = LAST_METER.with(|cell| cell.replace(Some(snapshot)) != Some(snapshot));
        changed |= moved;
    } else if LAST_METER.with(|cell| cell.replace(None).is_some()) {
        changed = true;
    }
    changed
}

/// The meter runs wherever Discord voice has sound, and for the gate's
/// slider while voice activity sends a processed microphone.
fn meter_gate(w: &mut Window) {
    let voice = &w.prefs.voice;
    let slider = super::linked(w) && !voice.push_to_talk() && voice.voice_modules.processed();
    let wanted = AVAILABLE || slider || w.areas.settings.mic_test.testing;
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

/// The meter's level, -100 dB with none.
fn level(w: &Window) -> f32 {
    w.areas
        .settings
        .gate
        .as_ref()
        .map_or(-100.0, |gate| gate.level().max(-100.0))
}

/// Notches across the row, lit up to the microphone's level.
fn notches(w: &Window) -> El {
    const COUNT: usize = 48;
    let look = &w.look;
    let shown = ((level(w) + 100.0) / 100.0).clamp(0.0, 1.0);
    let mut out = row()
        .key("settings/mic-test/meter")
        .w_full()
        .h(24.0)
        .gap(4.0);
    for at in 0..COUNT {
        let on = (at as f32 + 0.5) / COUNT as f32 <= shown;
        out = out.child(el().w(4.0).h_full().radius(2.0).fill(if on {
            look.accent
        } else {
            look.hover
        }));
    }
    out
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

/// The Discord gate's sensitivity, over the microphone's level as the gate
/// hears it. It rests, saying why, while the microphone goes out raw.
pub(super) fn sensitivity(w: &Window) -> El {
    let look = &w.look;
    let voice = &w.prefs.voice;
    let id = "settings/sensitivity";
    if !voice.voice_modules.processed() {
        return form::setting_below(
            w,
            id,
            Key::InputSensitivity,
            None,
            Some(form::note(
                w,
                tr(
                    "Off while your microphone goes out raw or in stereo: voice activity sends all the time.",
                ),
            )),
        );
    }
    let decibels = voice
        .input_sensitivity
        .unwrap_or(DEFAULT_SENSITIVITY as i32)
        .clamp(-80, 0);
    let gate = w.areas.settings.gate.as_ref();
    let sending = gate.is_some_and(GateMeter::sending);
    let at = |db: f32| ((db + 80.0) / 80.0).clamp(0.0, 1.0);
    let shown = at(level(w));
    let threshold = at(decibels as f32);
    let ink = if shown > at(-6.0) {
        look.danger
    } else if shown > at(-18.0) {
        look.accent
    } else {
        icebreak_rune_kit::widgets::presence_color(look, icebreak_model::chat::Presence::Online)
    };
    let bar = row()
        .key("settings/sensitivity/meter")
        .w_full()
        .h(8.0)
        .radius(4.0)
        .fill(look.hover)
        .child(el().grow(shown.max(0.001)).h_full().radius(4.0).fill(ink))
        .child(el().grow((1.0 - shown).max(0.001)).h_full());
    let mark = row()
        .w_full()
        .h(4.0)
        .child(el().grow(threshold.max(0.001)).h_full())
        .child(el().w(3.0).h_full().fill(look.text))
        .child(el().grow((1.0 - threshold).max(0.001)).h_full());
    let trouble = if !AVAILABLE {
        Some(tr(
            "Discord voice and its level aren't available on this system yet.",
        ))
    } else if gate.is_some_and(GateMeter::failed) {
        Some(tr(
            "Icebreak can't read this microphone. Check that it's connected, or choose another.",
        ))
    } else {
        None
    };
    let end = row()
        .gap(10.0)
        .items_center()
        .child(
            text(if sending {
                tr("Sending")
            } else {
                tr("Not sending")
            })
            .key("settings/sensitivity/sending")
            .font(type_::SMALL)
            .color(if sending { ink } else { look.muted }),
        )
        .child(form::stepper(
            w,
            id,
            format!("{decibels} dB"),
            move |w| w.prefs.set_sensitivity(decibels - 2),
            move |w| w.prefs.set_sensitivity(decibels + 2),
        ));
    let mut below = col().w_full().gap(2.0).child(bar).child(mark);
    if let Some(trouble) = trouble {
        below = below.child(form::note(w, trouble));
    }
    form::setting_below(w, id, Key::InputSensitivity, Some(end), Some(below))
}
