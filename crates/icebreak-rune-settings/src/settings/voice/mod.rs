//! Voice & Video, in five cards: the microphone and speakers with their
//! volumes and the mic test; how the microphone is sent (voice activity
//! with the gate's sensitivity, or push to talk with its key and release
//! delay); what Icebreak does to the voice (noise suppression, evening out,
//! the room's echo); the camera with its preview and how streams are
//! encoded; and, folded, how Discord calls send the microphone.
//!
//! While it shows it may run two things, each gone when it's left: the
//! camera being tried and the Discord gate's meter (`meter.rs`).

use crate::keybinds::WindowKeybinds;
mod meter;
mod video;

use icebreak_app_state::Action;
use icebreak_audio::{
    noise::{Strength, Suppressor},
    push_to_talk::{DEFAULT_RELEASE_DELAY, MOST_RELEASE_DELAY},
};
use icebreak_model::voice::{Command, Device};
use icebreak_text::i18n::{later, tr};
use rune::{El, Tx, col, row, text};

use super::{
    catalog::{Card, Key},
    form,
    keybinds::keys_row,
};
use crate::keybinds::Target;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

pub(super) use meter::sync;

const SUPPRESSORS: [Suppressor; 3] = [
    Suppressor::DeepFilterNet,
    Suppressor::RNNoise,
    Suppressor::Off,
];
const STRENGTHS: [Strength; 3] = [Strength::Full, Strength::Medium, Strength::Light];

/// Why a setting of the voice processing rests while the microphone goes
/// out raw or in stereo.
const UNPROCESSED: &str =
    later("Off while your microphone goes out raw or in stereo. See Advanced, below.");

/// Whether a Discord account is linked, for Discord calls' own settings.
pub(super) fn linked(w: &Window) -> bool {
    let state = w.client.state();
    !state.preview && (state.discord().linked || state.servers.iter().any(|s| s.discord))
}

pub(super) fn voice_page(w: &Window) -> El {
    col()
        .w_full()
        .gap(16.0)
        .child(devices_card(w))
        .child(input_card(w))
        .child(processing_card(w))
        .child(video::video_card(w))
        .child(video::advanced_card(w))
}

/// The devices to choose from under a device's row, the chosen one lit.
pub(super) fn device_list(
    w: &Window,
    prefix: &'static str,
    devices: &[Device],
    chosen: Option<&str>,
    pick: fn(String) -> Command,
) -> Option<El> {
    if devices.is_empty() {
        return None;
    }
    let look = &w.look;
    let mut list = col().w_full().gap(2.0);
    for dev in devices {
        let active = chosen == Some(dev.id.as_str());
        let id = dev.id.clone();
        list = list.child(
            row()
                .key(format!("settings/{prefix}/{}", dev.id))
                .role("button")
                .label(&dev.name)
                .focusable(true)
                .w_full()
                .px(10.0)
                .py(6.0)
                .items_center()
                .radius(6.0)
                .fill(if active { look.active } else { look.chat })
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    w.dispatch(Action::Voice(pick(id.clone())));
                    meter::device_changed(w, prefix, tx);
                })
                .child(text(&dev.name).font(type_::ROW).color(look.text).truncate()),
        );
    }
    Some(list)
}

/// The microphone's row when `input`, else the speakers'.
fn device_row(w: &Window, input: bool) -> El {
    let state = &w.client.state().voice;
    let (id, key, prefix, devices, chosen, none, pick): (_, _, _, &[Device], _, _, fn(_) -> _) =
        if input {
            (
                "settings/microphone",
                Key::Microphone,
                "mic",
                &state.microphones,
                state.microphone.as_deref(),
                tr("No microphone found. Connect one, then refresh."),
                Command::Microphone,
            )
        } else {
            (
                "settings/speakers",
                Key::Speakers,
                "speaker",
                &state.speakers,
                state.speaker.as_deref(),
                tr("No speakers found. Connect some, then refresh."),
                Command::Speaker,
            )
        };
    let list = device_list(w, prefix, devices, chosen, pick);
    let below = list.or_else(|| Some(form::note(w, none)));
    form::setting_below(w, id, key, None, below)
}

fn volume_row(w: &Window, input: bool) -> El {
    let voice = &w.prefs.voice;
    let (key, id, now) = if input {
        (
            Key::MicrophoneVolume,
            "settings/mic-volume",
            voice.microphone_volume,
        )
    } else {
        (
            Key::SpeakerVolume,
            "settings/speaker-volume",
            voice.speaker_volume,
        )
    };
    let now = now.unwrap_or(100);
    form::setting(
        w,
        id,
        key,
        Some(
            form::stepper(
                w,
                id,
                format!("{now}%"),
                move |w| w.prefs.set_device_volume(input, now.saturating_sub(10)),
                move |w| w.prefs.set_device_volume(input, now.saturating_add(10)),
            )
            .label(if input {
                tr("Microphone volume")
            } else {
                tr("Speaker volume")
            }),
        ),
    )
}

/// The microphone and the speakers with their volumes, and the mic test.
fn devices_card(w: &Window) -> El {
    let refresh = small_button(
        &w.look,
        "settings/refresh-devices",
        tr("Refresh devices"),
        Kind::Plain,
        |w| w.dispatch(Action::Voice(icebreak_model::voice::Command::Devices)),
    );
    let mut rows = vec![
        device_row(w, true),
        volume_row(w, true),
        device_row(w, false),
        volume_row(w, false),
    ];
    if icebreak_discord_voice::discord_audio::AVAILABLE {
        rows.push(meter::mic_test(w));
    }
    form::card_with(w, Card::Devices, Some(refresh), rows)
}

/// How the microphone is sent, and whether a call is joined unmuted.
fn input_card(w: &Window) -> El {
    let voice = &w.prefs.voice;
    let push = voice.push_to_talk();
    let mode = form::setting(
        w,
        "settings/input-mode",
        Key::InputMode,
        Some(form::choice(
            w,
            "settings/input-mode",
            &[tr("Voice activity"), tr("Push to talk")],
            Some(usize::from(push)),
            |w, at| {
                w.prefs.set_push_to_talk(at == 1);
                w.watch_keybinds();
            },
        )),
    );
    let mut rows = vec![
        mode,
        form::note(
            w,
            if push {
                tr("Icebreak sends your microphone only while you hold a key.")
            } else {
                tr("Icebreak sends your voice when it hears you speak.")
            },
        ),
    ];
    if push {
        rows.extend(push_to_talk(w));
    } else if linked(w) {
        rows.push(meter::sensitivity(w));
    }
    rows.push(form::switch(
        w,
        "settings/unmute-on-join",
        Key::UnmuteOnJoin,
        w.prefs.unmute_on_join,
        |w| {
            let next = !w.prefs.unmute_on_join;
            w.prefs.set_unmute_on_join(next);
        },
    ));
    let deafen = w.prefs.deafen_on_join;
    rows.push(
        form::line_row(
            w,
            "settings/deafen-on-join",
            "Join calls deafened",
            "",
            Some(form::pill(w, deafen)),
        )
        .role("button")
        .label("Join calls deafened")
        .focusable(true)
        .hover(w.look.hover)
        .on_press(move |w: &mut Window| w.prefs.set_deafen_on_join(!deafen)),
    );
    form::card(w, Card::Input, rows)
}

/// Push to talk's key, with its recording, and its release delay.
fn push_to_talk(w: &Window) -> [El; 2] {
    let voice = &w.prefs.voice;
    let recording = w
        .keybinds
        .recording
        .as_ref()
        .is_some_and(|recording| recording.target == Target::Talk);
    let keys = voice.push_to_talk_key.as_ref().map(|keys| keys.name());
    let note = if recording {
        tr("Press the keys to hold while you talk, together. Escape stops without changing it.")
            .to_owned()
    } else if keys.is_none() {
        tr("Push to talk is on, but no keybind is set, so your microphone sends nothing.")
            .to_owned()
    } else {
        w.keybinds.talk_note()
    };
    let delay = voice
        .push_to_talk_release_delay
        .unwrap_or(DEFAULT_RELEASE_DELAY)
        .min(MOST_RELEASE_DELAY);
    let shown = if delay >= 1000 {
        format!("{:.2} s", delay as f32 / 1000.0)
    } else {
        format!("{delay} ms")
    };
    let mut below = col()
        .w_full()
        .gap(4.0)
        .child(keys_row(w, Target::Talk, keys));
    if !note.is_empty() {
        below = below.child(
            text(note)
                .font(type_::SMALL)
                .color(w.look.muted)
                .w_full()
                .wrap(),
        );
    }
    [
        form::setting_below(
            w,
            "settings/push-to-talk",
            Key::PushToTalkKeybind,
            None,
            Some(below),
        ),
        form::setting(
            w,
            "settings/talk-delay",
            Key::PushToTalkDelay,
            Some(
                form::stepper(
                    w,
                    "settings/talk-delay",
                    shown,
                    move |w| w.prefs.set_talk_delay(delay.saturating_sub(20)),
                    move |w| w.prefs.set_talk_delay(delay + 20),
                )
                .label(tr("Push to talk release delay")),
            ),
        ),
    ]
}

/// Noise suppression and its strength, evening out, and the room's echo.
/// All but evening out are Discord calls' own, and rest while the
/// microphone goes out raw.
fn processing_card(w: &Window) -> El {
    let voice = &w.prefs.voice;
    let linked = linked(w);
    let processed = voice.voice_modules.processed();
    let mut rows = Vec::new();
    if linked {
        let noise = SUPPRESSORS
            .iter()
            .position(|kind| *kind == voice.noise_suppression);
        let strength = STRENGTHS
            .iter()
            .position(|kind| *kind == voice.noise_strength);
        let suppresses = voice.noise_suppression != Suppressor::Off;
        rows.push(form::setting(
            w,
            "settings/noise",
            Key::NoiseSuppression,
            processed.then(|| {
                form::choice(
                    w,
                    "settings/noise",
                    &["DeepFilterNet", "RNNoise", tr("Off")],
                    noise,
                    |w, at| w.prefs.set_suppressor(SUPPRESSORS[at]),
                )
            }),
        ));
        let strength_row = form::setting(
            w,
            "settings/noise-strength",
            Key::NoiseStrength,
            (processed && suppresses).then(|| {
                form::choice(
                    w,
                    "settings/noise-strength",
                    &[tr("Full"), tr("Medium"), tr("Light")],
                    strength,
                    |w, at| w.prefs.set_noise_strength(STRENGTHS[at]),
                )
            }),
        );
        rows.push(strength_row);
        if !processed {
            rows.push(form::note(w, tr(UNPROCESSED)));
        } else if !suppresses {
            rows.push(form::note(w, tr("Noise suppression is off.")));
        }
    }
    let level = voice.level_voice.unwrap_or(true);
    rows.push(form::switch(
        w,
        "settings/level-voice",
        Key::LevelVoice,
        level,
        move |w| w.prefs.set_level_voice(!level),
    ));
    if linked && processed {
        let echo = voice.reduce_room_echo;
        rows.push(form::switch(
            w,
            "settings/room-echo",
            Key::RoomEcho,
            echo,
            move |w| w.prefs.set_room_echo(!echo),
        ));
    }
    form::card(w, Card::Processing, rows)
}
