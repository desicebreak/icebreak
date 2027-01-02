//! Discord's input profiles: how much is done to the microphone, as one
//! choice. Each is a name for settings Voice & Video has, so the one in use
//! is read from those and nothing of its own is kept.

use icebreak_audio::{noise::Suppressor, voice_modules::Modules};
use icebreak_rune_kit::{ui::settings::Section, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, col};

use super::{close, popup_row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputProfile {
    /// DeepFilterNet takes out all but the voice.
    Isolation,
    /// The microphone as it comes.
    Studio,
    /// Anything else Voice & Video is set to.
    Custom,
}

impl InputProfile {
    const ALL: [Self; 3] = [Self::Isolation, Self::Studio, Self::Custom];

    fn of(suppressor: Suppressor, modules: &Modules) -> Self {
        if modules.raw && !modules.stereo {
            Self::Studio
        } else if modules.processed() && suppressor == Suppressor::DeepFilterNet {
            Self::Isolation
        } else {
            Self::Custom
        }
    }

    pub fn current(w: &Window) -> Self {
        let voice = &w.prefs.voice;
        Self::of(voice.noise_suppression, &voice.voice_modules)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Isolation => tr("Voice Isolation"),
            Self::Studio => tr("Studio"),
            Self::Custom => tr("Custom"),
        }
    }

    fn says(self) -> &'static str {
        match self {
            Self::Isolation => tr("Only your voice, without the noise"),
            Self::Studio => tr("Your microphone as it is, unprocessed"),
            Self::Custom => tr("Your own choices in Voice Settings"),
        }
    }

    /// Takes it up at once, in a call too. Custom is chosen in Settings.
    fn choose(self, w: &mut Window) {
        w.areas.calls.listing = None;
        match self {
            Self::Isolation => {
                w.prefs.change_modules(|modules| {
                    modules.raw = false;
                    modules.stereo = false;
                });
                super::device::choose_suppressor(w, Suppressor::DeepFilterNet);
            }
            Self::Studio => w.prefs.change_modules(|modules| {
                modules.raw = true;
                modules.stereo = false;
            }),
            Self::Custom => {
                close(w);
                w.open_settings_on(Section::Voice);
            }
        }
    }
}

/// The profiles to choose from, the one in use ticked.
pub fn list(w: &Window) -> El {
    let current = InputProfile::current(w);
    let rows = InputProfile::ALL.into_iter().map(|profile| {
        popup_row(
            w,
            format!("call/input-profile/{profile:?}"),
            profile.label(),
            Some(profile.says().to_owned()),
            Some(profile == current),
            Some(move |w: &mut Window| profile.choose(w)),
        )
    });
    col().w_full().gap(2.0).children(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_is_what_the_settings_amount_to() {
        let plain = Modules::default();
        let of = InputProfile::of;
        assert_eq!(
            of(Suppressor::DeepFilterNet, &plain),
            InputProfile::Isolation
        );
        assert_eq!(of(Suppressor::RNNoise, &plain), InputProfile::Custom);
        assert_eq!(of(Suppressor::Off, &plain), InputProfile::Custom);
        let raw = Modules { raw: true, ..plain };
        assert_eq!(of(Suppressor::DeepFilterNet, &raw), InputProfile::Studio);
        let stereo = Modules {
            stereo: true,
            ..plain
        };
        assert_eq!(of(Suppressor::DeepFilterNet, &stereo), InputProfile::Custom);
    }
}
