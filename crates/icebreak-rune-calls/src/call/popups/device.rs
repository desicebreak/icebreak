//! The device menus, in a call and out of one: the device to use and, on the
//! input side, the input profile, each opening its choices beside the menu;
//! the volume; and while in a call the microphone's level and noise
//! suppression.

use icebreak_app_state::Action;
use icebreak_audio::{meter::InputMeter, noise::Suppressor, volume::MAX_PERCENT};
use icebreak_model::voice::Command;
use icebreak_model::voice::{Device, NAMED};
pub use icebreak_rune_kit::device_menu::device_label;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, col, el, row, text};

use super::{
    close,
    input_profile::{self, InputProfile},
    popup_row,
};
use crate::call::slider;
use icebreak_rune_kit::{
    icons,
    look::type_,
    segments::{self, Segment},
    ui::{call::DeviceList, settings::Section},
    widgets::line,
    window::Window,
};

/// The rows that open choices, and how tall those are before they scroll.
const DEVICES_ROW: &str = "call/device-list";
const PROFILES_ROW: &str = "call/input-profile";
const CHOICES_TALLEST: f32 = 420.0;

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

/// How loud calls send the microphone (`input`) or play, kept as the drag
/// lets go.
pub fn device_volume(w: &mut Window, input: bool, value: u32, done: bool) {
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

/// A row naming what's in use, whose press shows `list` beside the menu, or
/// under the row on a phone.
fn choices_row(w: &Window, key: &str, label: &str, now: String, list: DeviceList) -> El {
    let open = w.areas.calls.listing == Some(list);
    let chevron = match (w.compact(), open) {
        (false, _) => &icons::CHEVRON_RIGHT,
        (true, false) => &icons::CHEVRON_DOWN,
        (true, true) => &icons::CHEVRON_UP,
    };
    let row = popup_row(
        w,
        key,
        label,
        Some(now),
        None,
        Some(move |w: &mut Window| {
            let listing = &mut w.areas.calls.listing;
            *listing = (*listing != Some(list)).then_some(list);
        }),
    )
    .child(icons::draw(chevron, 16.0, w.look.secondary));
    let row = if open { row.fill(w.look.hover) } else { row };
    if open && w.compact() {
        return col().w_full().child(row).children(choices(w));
    }
    row
}

/// The choices open from a device menu.
fn choices(w: &Window) -> Option<El> {
    let input = w.areas.calls.popup == Some(super::Popup::Input);
    Some(match w.areas.calls.listing? {
        DeviceList::Devices => devices(w, input),
        DeviceList::Profiles => input_profile::list(w),
    })
}

/// The open choices on a card beside the row they're for.
pub fn side(w: &Window) -> Option<El> {
    let list = w.areas.calls.listing?;
    let anchor = match list {
        DeviceList::Devices => DEVICES_ROW,
        DeviceList::Profiles => PROFILES_ROW,
    };
    let rows = col()
        .w_full()
        .padding(6.0)
        .shrink()
        .min_h(0.0)
        .max_h(CHOICES_TALLEST)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(choices(w)?);
    Some(
        super::panel(&w.look, "call/device-side", 300.0, rows).anchored_fit(
            anchor,
            rune::Side::Right,
            rune::Align::Start,
            12.0,
        ),
    )
}

/// The devices there are, the one in use ticked.
fn devices(w: &Window, input: bool) -> El {
    let voice = &w.client.state().voice;
    let (devices, chosen) = if input {
        (&voice.microphones, voice.microphone.as_deref())
    } else {
        (&voice.speakers, voice.speaker.as_deref())
    };
    if devices.is_empty() {
        let empty = if input {
            tr("No microphones found. Connect one, then reopen this menu.")
        } else {
            tr("No speakers found. Connect one, then reopen this menu.")
        };
        return text(empty)
            .font(type_::SMALL)
            .color(w.look.muted)
            .px(8.0)
            .wrap();
    }
    let (rows, current) = device_rows(devices, chosen);
    col()
        .w_full()
        .gap(2.0)
        .children(rows.iter().enumerate().map(|(index, label)| {
            let press = (index < devices.len())
                .then_some(move |w: &mut Window| choose_device(w, input, index));
            let ticked = Some(current == Some(index));
            popup_row(
                w,
                format!("call/device/{index}"),
                label,
                None,
                ticked,
                press,
            )
            .help(label)
        }))
}

/// A device menu: the device in use and the input profile, which open their
/// choices; how loud; in a call the microphone's level and noise
/// suppression; Voice Settings.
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
    let mut menu = col().w_full().padding(6.0).gap(4.0).child(choices_row(
        w,
        DEVICES_ROW,
        &i18n::fill(tr("{} Device"), &[&kind]),
        subtitle,
        DeviceList::Devices,
    ));
    // Discord calls alone have the processing it chooses between.
    if input && state.discord().user.is_some() {
        menu = menu.child(choices_row(
            w,
            PROFILES_ROW,
            tr("Input Profile"),
            InputProfile::current(w).label().to_owned(),
            DeviceList::Profiles,
        ));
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
    if input && voice.active() {
        menu = menu.child(input_level(w));
        if state.discord().user.is_some() {
            menu = menu.child(line(look)).child(noise_choices(w));
        }
    }
    menu.child(line(look)).child(
        popup_row(
            w,
            "call/voice-settings-device",
            tr("Voice Settings"),
            None,
            None,
            Some(|w: &mut Window| {
                close(w);
                w.open_settings_on(Section::Voice);
            }),
        )
        .child(icons::draw(&icons::SETTINGS, 16.0, look.secondary)),
    )
}

/// A device chosen, the microphone's or the speakers', by its row.
fn choose_device(w: &mut Window, input: bool, index: usize) {
    w.areas.calls.listing = None;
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
    if input && w.areas.calls.meter.is_some() {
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
    let kinds = [
        (
            "call/noise-deepfilter",
            tr("DeepFilterNet"),
            Suppressor::DeepFilterNet,
        ),
        ("call/noise-rnnoise", tr("RNNoise"), Suppressor::RNNoise),
        ("call/noise-off", tr("Off"), Suppressor::Off),
    ];
    let shown = kinds.map(|(key, label, kind)| Segment::new(key, label, current == kind));
    col()
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(6.0)
        .child(
            text(tr("Noise suppression"))
                .font(type_::SMALL)
                .color(look.secondary),
        )
        .child(segments::wide(w, shown, move |w, at| {
            if let Some((.., kind)) = kinds.get(at) {
                choose_suppressor(w, *kind);
            }
        }))
}

/// The soundboard's volume, which Discord keeps, as the drag leaves it.
pub fn soundboard_volume(w: &Window, key: &str) -> slider::Slider {
    let value = w.areas.calls.soundboard_volume.unwrap_or_else(|| {
        icebreak_audio::volume::to_slider(w.client.state().discord().soundboard_volume / 100.0)
            .round()
            .clamp(0.0, 100.0) as u32
    });
    slider::Slider {
        key: key.into(),
        label: tr("Soundboard volume").into(),
        value,
        end: 100,
        shown: format!("{value}%"),
    }
}

/// The soundboard's volume dragged to `value`, and `done`.
pub fn set_soundboard_volume(w: &mut Window, value: u32, done: bool) {
    if done {
        w.areas.calls.soundboard_volume = None;
        w.dispatch(Action::SoundboardVolume(value as f32));
    } else {
        w.areas.calls.soundboard_volume = Some(value);
    }
}

/// The soundboard's volume, from the soundboard button.
pub fn soundboard_slider(w: &Window) -> El {
    col()
        .w_full()
        .px(14.0)
        .py(10.0)
        .child(soundboard_volume(w, "call/soundboard-volume").view(w, set_soundboard_volume))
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
        .child(segments);
    if let Some(note) = note {
        level = level.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    level
}
