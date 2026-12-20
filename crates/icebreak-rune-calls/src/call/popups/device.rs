//! The device menus: the device to use, its volume, and on the input side
//! the microphone's level and noise suppression.

use icebreak_app_state::Action;
use icebreak_audio::{meter::InputMeter, noise::Suppressor, volume::MAX_PERCENT};
use icebreak_model::voice::Command;
use icebreak_model::voice::{Device, NAMED};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, col, el, row, text};

use super::{close, popup_row};
use crate::call::slider;
use icebreak_rune_kit::{look::type_, ui::settings::Section, widgets::line, window::Window};

/// A device menu's rows before its list scrolls.
const DEVICES_SHOWN: usize = 5;

/// The microphone's level, in segments.
const SEGMENTS: usize = 24;

const DEFAULT_DEVICE: &str = "name:default: ";

/// A device menu's rows and the chosen one's: without a choice, voice uses
/// the system's default, listed first; a chosen device that isn't connected
/// shows last, as not connected.
pub fn device_rows(devices: &[Device], chosen: Option<&str>) -> (Vec<String>, Option<usize>) {
    let mut rows: Vec<String> = devices
        .iter()
        .map(|device| device_label(&device.name))
        .collect();
    let index = match chosen {
        None => (!devices.is_empty()).then_some(0),
        Some(chosen) => Some(
            devices
                .iter()
                .position(|device| device.id == chosen)
                .or_else(|| {
                    let default = |id: &str| id.starts_with(DEFAULT_DEVICE);
                    default(chosen)
                        .then(|| devices.iter().position(|device| default(&device.id)))
                        .flatten()
                })
                .unwrap_or_else(|| {
                    let name = chosen
                        .strip_prefix(NAMED)
                        .map_or_else(|| tr("Chosen device").to_owned(), device_label);
                    rows.push(i18n::fill(tr("{} (not connected)"), &[&name]));
                    rows.len() - 1
                }),
        ),
    };
    (rows, index)
}

pub fn device_label(name: &str) -> String {
    match name.strip_prefix("default: ") {
        Some(device) => i18n::fill(tr("Default ({})"), &[&device]),
        None => name.to_owned(),
    }
}

/// A device menu's volume: how loud calls send the microphone or play,
/// kept as the drag lets go.
fn device_volume(w: &mut Window, input: bool, value: u32, done: bool) {
    let value = value.min(u32::from(MAX_PERCENT)) as u16;
    let voice = &mut w.prefs.voice;
    let key = if input {
        voice.microphone_volume = Some(value);
        "microphone_volume"
    } else {
        voice.speaker_volume = Some(value);
        "speaker_volume"
    };
    let gain = |value: Option<u16>| {
        icebreak_audio::volume::from_slider(f32::from(value.unwrap_or(100).min(MAX_PERCENT)))
    };
    icebreak_audio::volume::set_microphone(gain(voice.microphone_volume));
    icebreak_audio::volume::set_speakers(gain(voice.speaker_volume));
    if done {
        w.prefs.set_value(key, &value);
    }
}

/// Noise suppression off, or back on to the kind last used before Off
/// (DeepFilterNet unless another was), saved, as the dock's toggle.
pub fn toggle_noise(w: &mut Window) {
    let next = if w.prefs.voice.noise_suppression == Suppressor::Off {
        w.areas.calls.noise_last
    } else {
        Suppressor::Off
    };
    choose_suppressor(w, next);
}

pub fn choose_suppressor(w: &mut Window, suppressor: Suppressor) {
    if suppressor != Suppressor::Off {
        w.areas.calls.noise_last = suppressor;
    }
    w.prefs.voice.noise_suppression = suppressor;
    icebreak_audio::noise::set(suppressor);
    w.prefs.set_value("noise_suppression", &suppressor);
}

/// A device menu: the device in use, which opens the list of them; how
/// loud; for the microphone its level and noise suppression; Voice
/// Settings.
pub fn menu(w: &Window, input: bool) -> El {
    let look = &w.look;
    let state = w.client.state();
    let voice = &state.voice;
    let (devices, chosen) = if input {
        (&voice.microphones, voice.microphone.as_deref())
    } else {
        (&voice.speakers, voice.speaker.as_deref())
    };
    let (rows, current) = device_rows(devices, chosen);
    let kind = if input { tr("Input") } else { tr("Output") };
    let subtitle = if devices.is_empty() {
        tr("None found").to_owned()
    } else {
        current
            .and_then(|current| rows.get(current).cloned())
            .unwrap_or_else(|| tr("System default").to_owned())
    };
    let mut menu = col().w_full().padding(6.0).gap(4.0).child(popup_row(
        look,
        "call/device-list",
        &i18n::fill(tr("{} Device"), &[&kind]),
        Some(subtitle),
        None,
        Some(|w: &mut Window| w.areas.calls.listing ^= true),
    ));
    if w.areas.calls.listing {
        if rows.is_empty() {
            let empty = if input {
                tr("No microphones found. Connect one, then reopen this menu.")
            } else {
                tr("No speakers found. Connect one, then reopen this menu.")
            };
            menu = menu.child(
                text(empty)
                    .font(type_::SMALL)
                    .color(look.muted)
                    .px(8.0)
                    .wrap(),
            );
        } else {
            let mut list = col().w_full();
            for (index, label) in rows.iter().enumerate() {
                let press = (index < devices.len()).then_some(move |w: &mut Window| {
                    choose_device(w, input, index);
                });
                list = list.child(popup_row(
                    look,
                    format!("call/device/{index}"),
                    label,
                    None,
                    Some(current == Some(index)),
                    press,
                ));
            }
            let shown = devices.len().clamp(1, DEVICES_SHOWN) as f32;
            menu = menu.child(list.h(shown * 36.0 + 4.0).scroll(ScrollSpec {
                stick_bottom: false,
            }));
        }
    }
    let volume = if input {
        w.prefs.voice.microphone_volume
    } else {
        w.prefs.voice.speaker_volume
    }
    .map_or(100, u32::from);
    menu = menu.child(line(look)).child(
        col().w_full().px(8.0).py(4.0).child(
            slider::volume(
                if input {
                    "call/input-volume"
                } else {
                    "call/output-volume"
                },
                i18n::fill(tr("{} Volume"), &[&kind]),
                volume,
            )
            .view(w, move |w, position, done| {
                device_volume(w, input, slider::percent(position), done);
            }),
        ),
    );
    if input {
        menu = menu.child(line(look)).child(input_level(w));
        if state.discord().user.is_some() {
            menu = menu.child(line(look)).child(noise_choices(w));
        }
    }
    menu.child(line(look)).child(popup_row(
        look,
        "call/voice-settings-device",
        tr("Voice Settings"),
        None,
        None,
        Some(|w: &mut Window| {
            close(w);
            w.open_settings_on(Section::Voice);
        }),
    ))
}

/// A device chosen, the microphone's or the speakers', by its row.
fn choose_device(w: &mut Window, input: bool, index: usize) {
    w.areas.calls.listing = false;
    let voice = &w.client.state().voice;
    let devices = if input {
        &voice.microphones
    } else {
        &voice.speakers
    };
    let Some(device) = devices.get(index) else {
        return;
    };
    let id = device.id.clone();
    if input {
        // The level follows the microphone chosen.
        w.areas.calls.meter = Some(InputMeter::start(Some(&id)));
    }
    w.dispatch(Action::Voice(if input {
        Command::Microphone(id)
    } else {
        Command::Speaker(id)
    }));
}

fn noise_choices(w: &Window) -> El {
    let look = &w.look;
    let current = w.prefs.voice.noise_suppression;
    let mut choices = row().w_full().gap(4.0);
    for (key, label, kind) in [
        (
            "call/noise-deepfilter",
            tr("DeepFilterNet"),
            Suppressor::DeepFilterNet,
        ),
        ("call/noise-rnnoise", tr("RNNoise"), Suppressor::RNNoise),
        ("call/noise-off", tr("Off"), Suppressor::Off),
    ] {
        choices = choices.child(
            row()
                .key(key)
                .role("button")
                .label(label)
                .focusable(true)
                .grow(1.0)
                .h(28.0)
                .center()
                .radius(6.0)
                .fill(if current == kind {
                    look.accent
                } else {
                    look.hover
                })
                .on_press(move |w: &mut Window| choose_suppressor(w, kind))
                .child(text(label).font(type_::SMALL).color(if current == kind {
                    look.on_accent
                } else {
                    look.text
                })),
        );
    }
    col()
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(4.0)
        .child(
            text(tr("NOISE SUPPRESSION"))
                .font(type_::HEADING)
                .color(look.muted),
        )
        .child(choices)
}

/// The soundboard's volume, from the soundboard button.
pub fn soundboard_slider(w: &Window) -> El {
    let value = w.areas.calls.soundboard_volume.unwrap_or_else(|| {
        icebreak_audio::volume::to_slider(w.client.state().discord().soundboard_volume / 100.0)
            .round()
            .clamp(0.0, 100.0) as u32
    });
    col().w_full().px(14.0).py(10.0).child(
        slider::Slider {
            key: "call/soundboard-volume".into(),
            label: tr("Soundboard volume").into(),
            value,
            end: 100,
            shown: format!("{value}%"),
        }
        .view(w, |w, value, done| {
            if !done {
                w.areas.calls.soundboard_volume = Some(value);
                return;
            }
            let value = w.areas.calls.soundboard_volume.take().unwrap_or(value);
            w.dispatch(Action::SoundboardVolume(value as f32));
        }),
    )
}

/// The microphone's level as a row of segments: muted, it still shows, in a
/// faded green, heard here and sent nowhere.
fn input_level(w: &Window) -> El {
    let look = &w.look;
    let muted = w.client.state().voice.muted;
    let lit = icebreak_rune_kit::look::rgb(0x43b581);
    let lit = if muted { lit.alpha(0.4) } else { lit };
    let level = w.areas.calls.meter.as_ref().map_or(0.0, InputMeter::level);
    let mut segments = row().w_full().h(10.0).gap(3.0);
    for segment in 0..SEGMENTS {
        let on = (segment as f32 + 0.5) / SEGMENTS as f32 <= level;
        segments = segments.child(el().grow(1.0).h(10.0).radius(2.0).fill(if on {
            lit
        } else {
            look.line
        }));
    }
    let note = if !icebreak_audio::meter::AVAILABLE {
        Some(tr("The level meter isn't available on this system yet."))
    } else if w.areas.calls.meter.as_ref().is_some_and(InputMeter::failed) {
        Some(tr(
            "Icebreak can't read this microphone. Check that it's connected, or choose another.",
        ))
    } else if muted {
        Some(tr("Muted. Nothing you say is sent."))
    } else {
        None
    };
    let mut level = col()
        .key("call/input-level")
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(8.0)
        .child(
            text(tr("INPUT LEVEL"))
                .font(type_::HEADING)
                .color(look.muted),
        )
        .child(segments);
    if let Some(note) = note {
        level = level.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    level
}
