//! The user's own sound files: one stored once decoded, or taken away
//! again.

use std::sync::Arc;

use icebreak_themes::themes::media::SoundSlot;

use icebreak_rune_kit::window::Window;

pub(crate) trait WindowCustomSounds {
    /// Stores a newly decoded custom sound file or displays its decode/save error.
    fn custom_sound_ready(&mut self, slot: SoundSlot, result: Result<Arc<[i16]>, String>);
    /// Removes a custom sound file and reverts its slot to the default sound.
    fn remove_custom_sound(&mut self, slot: SoundSlot);
}

impl WindowCustomSounds for Window {
    fn custom_sound_ready(&mut self, slot: SoundSlot, result: Result<Arc<[i16]>, String>) {
        match result {
            Ok(samples) => {
                self.around.custom_sound_error = None;
                self.around.custom_sounds.insert(slot, samples);
                self.prefs
                    .set_custom_sound_choice(slot, icebreak_rune_kit::custom_sounds::Choice::File);
                crate::areas::settings::settings::apply_rings(self);
            }
            Err(error) => {
                self.around.custom_sound_error = Some(error);
            }
        }
    }

    fn remove_custom_sound(&mut self, slot: SoundSlot) {
        if let Err(error) = icebreak_rune_kit::custom_sounds::remove(self.client.root(), slot) {
            self.around.custom_sound_error = Some(icebreak_core::i18n::fill(
                icebreak_core::i18n::tr("Couldn't remove the sound. {}"),
                &[&error.to_string()],
            ));
            return;
        }
        self.around.custom_sound_error = None;
        self.around.custom_sounds.remove(&slot);
        self.prefs
            .set_custom_sound_choice(slot, icebreak_rune_kit::custom_sounds::Choice::Default);
        crate::areas::settings::settings::apply_rings(self);
    }
}
