//! Soundboard in a Discord server's settings: listing the server's sounds,
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use icebreak_protocol::chat::{GuildSettings, PickedSound, ServerSound, SoundForm};

/// Soundboard slots by boost tier (levels 0 to 3).
pub const SOUNDBOARD_SLOTS: [usize; 4] = [8, 24, 36, 48];
/// And with `MORE_SOUNDBOARD`, as Discord's client counts them.
pub const MORE_SOUNDBOARD_SLOTS: usize = 200;
pub const SOUND_NAME_LIMIT: usize = 32;
pub const SOUND_EMOJI_LIMIT: usize = 32;

/// Something done on Soundboard in Server Settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundInput {
    Upload,
    Edit(String),
    Name(String),
    Volume(u8),
    Emoji(String),
    PickFile(PathBuf),
    /// A file dropped on the page, which opens the form with it.
    Drop(PathBuf),
    Save,
    /// Closes the open dialog: Delete's question, else the form.
    Cancel,
    /// The X on a sound's row: asks first, as Discord's client does.
    Delete(String),
    /// Delete in that question.
    ConfirmDelete,
}

/// The Upload / Edit Sound form while it's open.
#[derive(Clone, Debug, Default)]
pub struct SoundDraft {
    /// The sound being edited; `None` when uploading a new one.
    pub editing: Option<String>,
    /// Preserved custom emoji id when editing without changing the emoji text.
    pub emoji_id: Option<String>,
    pub form: SoundForm,
    pub file: Option<PickedSound>,
    pub file_name: String,
    pub reading: Option<PathBuf>,
    pub saving: bool,
    pub error: Option<String>,
}

impl SoundDraft {
    /// Ready to send: name is 2 to 32 characters, not reading/saving, and a
    /// new upload has a validated audio file.
    pub fn ready(&self) -> bool {
        let name = self.form.name.trim().chars().count();
        !self.saving
            && self.reading.is_none()
            && (2..=SOUND_NAME_LIMIT).contains(&name)
            && (self.editing.is_some() || self.file.is_some())
    }
}

/// Soundboard settings page, as Discord sent its sounds.
#[derive(Clone, Debug)]
pub struct SoundboardPage {
    pub sounds: Vec<ServerSound>,
    pub settings: GuildSettings,
    pub draft: Option<SoundDraft>,
    /// The sound Delete asks about, by id.
    pub confirm: Option<String>,
    pub pending: usize,
}

impl SoundboardPage {
    pub fn new(sounds: Vec<ServerSound>, settings: GuildSettings) -> Self {
        Self {
            sounds,
            settings,
            draft: None,
            confirm: None,
            pending: 0,
        }
    }

    pub fn slots(&self) -> usize {
        let level = if self.settings.has("MORE_SOUNDBOARD") {
            MORE_SOUNDBOARD_SLOTS
        } else {
            SOUNDBOARD_SLOTS[usize::from(self.settings.premium_tier.min(3))]
        };
        let extra = self.settings.extra_sound_slots.unwrap_or_default();
        level.max(SOUNDBOARD_SLOTS[0] + usize::from(extra))
    }

    pub fn free(&self) -> usize {
        self.slots().saturating_sub(self.sounds.len())
    }

    pub fn full(&self) -> bool {
        self.free() == 0
    }

    pub fn sound(&self, id: &str) -> Option<&ServerSound> {
        self.sounds.iter().find(|sound| sound.id == id)
    }

    pub fn answered(&mut self, sounds: Option<Vec<ServerSound>>) {
        self.pending = self.pending.saturating_sub(1);
        if let Some(sounds) = sounds.filter(|_| self.pending == 0) {
            self.sounds = sounds;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_follow_the_level_the_extra_ones_and_the_feature() {
        let slots = |premium_tier, extra, features: &[&str]| {
            let settings = GuildSettings {
                premium_tier,
                extra_sound_slots: extra,
                features: features.iter().map(|&feature| feature.into()).collect(),
                ..GuildSettings::default()
            };
            SoundboardPage::new(vec![], settings).slots()
        };
        assert_eq!((slots(0, None, &[]), slots(2, Some(28), &[])), (8, 36));
        assert_eq!(slots(0, Some(16), &[]), 24, "bought without a level");
        assert_eq!(slots(1, None, &["MORE_SOUNDBOARD"]), 200);
    }
}
