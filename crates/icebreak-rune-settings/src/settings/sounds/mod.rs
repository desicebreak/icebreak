//! Sounds: the sound set, volumes and the user's own sound files, and
//! with Discord linked the soundboard's volume and entrance sounds.

mod board;
pub mod custom;
mod streamer;

use self::custom::WindowCustomSounds;
use icebreak_audio::{
    ring::{self, Ringer, Tone},
    sounds::{Sound, SoundSet},
};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, later, tr};
use icebreak_themes::themes::media::SoundSlot;
use rune::{El, col, row, text};

pub(super) use streamer::streamer_page;

use super::{
    catalog::{Card, Key},
    form,
};
use icebreak_rune_calls::call::slider::Slider;
use icebreak_rune_kit::{custom_sounds::Choice, look::type_, widgets::Kind, window::Window};

const SOUND_SETS: [&str; 6] = [
    later("New Kalimba"),
    later("Felt piano"),
    later("Soft marimba"),
    later("Mellow Rhodes"),
    later("Glow"),
    later("Flute"),
];

/// Each of Icebreak's sounds, in `Sound::ALL`'s order.
const SOUND_NAMES: [&str; 14] = [
    later("Someone joins the call"),
    later("Someone leaves the call"),
    later("Muting"),
    later("Unmuting"),
    later("Deafening"),
    later("Undeafening"),
    later("A message"),
    later("A mention"),
    later("Someone starts watching a stream"),
    later("Someone stops watching a stream"),
    later("Someone starts streaming"),
    later("Someone stops streaming"),
    later("Push to talk activate"),
    later("Push to talk deactivate"),
];

/// What `slot` plays: a file is the choice where one was saved and none
/// was made (`custom_sound_choices`).
fn choice(w: &Window, slot: SoundSlot) -> Choice {
    let file = w.around.custom_sounds.contains_key(&slot);
    match w.prefs.sounds.custom_sound_choices.get(&slot).copied() {
        None if file => Choice::File,
        Some(Choice::File) if !file => Choice::Default,
        choice => choice.unwrap_or_default(),
    }
}

/// Keeps `choice` for `slot`; Default is kept by name while a file is
/// saved, so the file isn't taken for the choice.
fn select(w: &mut Window, slot: SoundSlot, choice: Choice) {
    let file = w.around.custom_sounds.contains_key(&slot);
    let choices = &mut w.prefs.sounds.custom_sound_choices;
    if choice == Choice::Default && !file {
        choices.remove(&slot);
    } else {
        choices.insert(slot, choice);
    }
    let choices = choices.clone();
    w.prefs.put("custom_sound_choices", &choices);
    if matches!(slot, SoundSlot::Ring | SoundSlot::Ringback) {
        apply_rings(w);
    }
}

/// Hands the call tones' files to the ringer while the custom set is on.
pub fn apply_rings(w: &Window) {
    let custom = w.prefs.sounds.custom_sound_set;
    ring::set_custom(Tone::ALL.map(|tone| {
        let slot = match tone {
            Tone::Incoming => SoundSlot::Ring,
            Tone::Outgoing => SoundSlot::Ringback,
        };
        (custom && choice(w, slot) == Choice::File)
            .then(|| w.around.custom_sounds.get(&slot).cloned())
            .flatten()
    }));
}

/// Plays `slot` as it would sound: a call tone through the ringer, the
/// rest as the app plays it.
fn preview(w: &mut Window, slot: SoundSlot) {
    w.areas.settings.sounds.ring_preview = None;
    let tone = match slot {
        SoundSlot::Ring => Tone::Incoming,
        SoundSlot::Ringback => Tone::Outgoing,
        _ => {
            if let Some(sound) = slot.app_sound() {
                w.play(sound, 1.0);
            }
            return;
        }
    };
    let speaker = w.client.state().voice.speaker.clone();
    match Ringer::preview(tone, speaker.as_deref()) {
        Ok(ringer) => w.areas.settings.sounds.ring_preview = Some(ringer),
        Err(error) => {
            w.around.custom_sound_error = Some(fill(
                tr("Couldn't play the sound. {}"),
                &[&error.to_string()],
            ));
        }
    }
}

/// Turns the custom set on or off; its files play only while it's on.
fn enable(w: &mut Window, on: bool) {
    w.prefs.set_custom_sound_set(on);
    w.around.custom_sound_error = None;
    w.areas.settings.sounds.ring_preview = None;
    apply_rings(w);
}

fn choose(w: &mut Window, slot: SoundSlot) {
    let root = w.client.root().to_path_buf();
    w.around.custom_sound_error = None;
    w.ask(icebreak_rune_kit::dialogs::Ask::CustomSound { root, slot });
}

/// Asks for the sounds once the page has an entrance sound to name.
pub(super) fn sync(w: &mut Window) {
    if !w.settings.open || w.settings.section != super::Section::Sounds {
        return;
    }
    let state = w.client.state();
    let unnamed = state.sound_catalog.is_none() && !state.discord().join_sounds.is_empty();
    if unnamed && !w.areas.settings.sounds.asked_names {
        w.areas.settings.sounds.asked_names = true;
        w.dispatch(icebreak_app_state::Action::LoadSoundCatalog);
    }
}

pub(super) fn sounds_page(w: &Window) -> El {
    let sounds = &w.prefs.sounds;
    let set = SoundSet::ALL
        .iter()
        .position(|set| *set == sounds.sound_set);
    let volume = sounds.sound_volume.unwrap_or(100);
    let custom = sounds.custom_sound_set;
    let options: Vec<&str> = SOUND_SETS.iter().map(|name| tr(name)).collect();
    let rows = vec![
        form::setting_below(
            w,
            "settings/sound-set",
            Key::SoundSet,
            None,
            Some(
                form::choice_wide(w, "settings/sound-set", &options, set, |w, at| {
                    w.prefs.set_sound_set(SoundSet::ALL[at]);
                    w.play(Sound::Message, 1.0);
                })
                .flex_wrap(),
            ),
        ),
        form::setting(
            w,
            "settings/sound-volume",
            Key::SoundVolume,
            Some(
                Slider {
                    key: "settings/sound-volume/slider".into(),
                    label: tr("Event volume").into(),
                    value: u32::from(volume),
                    end: 200,
                    shown: format!("{volume}%"),
                }
                .line(w, |w, value, done| {
                    let value = value.min(200) as u8;
                    w.prefs.sounds.sound_volume = Some(value);
                    if done {
                        w.prefs.set_sound_volume(value);
                        w.play(Sound::Message, 1.0);
                    }
                }),
            ),
        ),
        form::switch(
            w,
            "settings/adjust-each-sound",
            Key::AdjustEachSound,
            sounds.adjust_each_sound,
            |w| {
                let on = !w.prefs.sounds.adjust_each_sound;
                w.prefs.set_adjust_each_sound(on);
            },
        ),
        form::switch(
            w,
            "settings/custom-sound-set",
            Key::CustomSounds,
            custom,
            |w| enable(w, !w.prefs.sounds.custom_sound_set),
        ),
    ];
    let mut page = col()
        .w_full()
        .gap(14.0)
        .child(form::note_flush(
            w,
            tr(
                "Call tones and sounds for messages, voice and streams play on the speakers chosen for calls.",
            ),
        ))
        .child(form::card(w, Card::Sounds, rows));
    if custom || sounds.adjust_each_sound {
        page = page.child(each_sound(w));
    }
    if super::voice::linked(w) {
        page = page.child(board::card(w));
    }
    page
}

/// Each sound's row: the call tones' while the custom set is on, then
/// Icebreak's, with their volumes and files.
fn each_sound(w: &Window) -> El {
    let sounds = &w.prefs.sounds;
    let mut rows = Vec::new();
    if let Some(error) = &w.around.custom_sound_error {
        rows.push(
            text(error.as_str())
                .key("settings/custom-sound-error")
                .font(type_::SMALL)
                .color(w.look.danger)
                .w_full()
                .wrap(),
        );
    }
    if sounds.custom_sound_set {
        for (slot, name) in [
            (SoundSlot::Ring, tr("Incoming call")),
            (SoundSlot::Ringback, tr("Outgoing call")),
        ] {
            rows.push(sound_row(w, slot, name, None));
        }
    }
    for (&name, sound) in SOUND_NAMES.iter().zip(Sound::ALL) {
        let level = sounds
            .adjust_each_sound
            .then(|| sounds.each_sound.get(&sound).copied().unwrap_or(100));
        rows.push(sound_row(w, SoundSlot::of_sound(sound), tr(name), level));
    }
    form::titled(w, tr("Each sound"), rows)
}

fn slot_key(slot: SoundSlot) -> &'static str {
    slot.name()
}

/// One sound: its name, its volume while each is adjusted, where it
/// comes from while the custom set is on, and Play.
fn sound_row(w: &Window, slot: SoundSlot, name: &str, level: Option<u8>) -> El {
    let look = &w.look;
    let id = format!("settings/sound/{}", slot_key(slot));
    let mut end = row().gap(6.0).items_center();
    if let (Some(level), Some(sound)) = (level, slot.app_sound()) {
        end = end.child(form::stepper(
            w,
            &format!("{id}/volume"),
            format!("{level}%"),
            move |w| {
                w.prefs.set_each_sound(sound, level.saturating_sub(10));
                w.play(sound, 1.0);
            },
            move |w| {
                w.prefs.set_each_sound(sound, level.saturating_add(10));
                w.play(sound, 1.0);
            },
        ));
    }
    if w.prefs.sounds.custom_sound_set {
        let has_file = w.around.custom_sounds.contains_key(&slot);
        if has_file {
            end = end.child(
                icons::icon_button(
                    look,
                    format!("{id}/remove"),
                    &icons::X,
                    tr("Close"),
                    Kind::Plain,
                    move |w| {
                        w.remove_custom_sound(slot);
                        w.areas.settings.sounds.ring_preview = None;
                    },
                )
                .label(tr("Remove uploaded file")),
            );
        }
        let mut options = vec![tr("Default"), tr("Custom")];
        if has_file {
            options.push(tr("Uploaded file"));
        }
        let current = match choice(w, slot) {
            Choice::Default => 0,
            Choice::File => 2,
        };
        end = end.child(form::choice(
            w,
            &format!("{id}/source"),
            &options,
            Some(current),
            move |w, at| match at {
                0 => {
                    select(w, slot, Choice::Default);
                    preview(w, slot);
                }
                1 => choose(w, slot),
                _ => {
                    select(w, slot, Choice::File);
                    preview(w, slot);
                }
            },
        ));
    }
    end = end.child(
        icons::icon_button(
            look,
            format!("{id}/play"),
            &icons::PLAY,
            tr("Play"),
            Kind::Plain,
            move |w| {
                preview(w, slot);
            },
        )
        .label(tr("Play")),
    );
    row()
        .key(id)
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(10.0)
        .items_center()
        .flex_wrap()
        .child(
            text(name)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .min_w(160.0)
                .wrap(),
        )
        .child(end)
}
