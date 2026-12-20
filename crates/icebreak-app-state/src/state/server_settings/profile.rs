//! Server Profile: the server's name, icon and description, as Discord's
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::state::PictureEdit;
use icebreak_protocol::chat::{ServerProfile, ServerSettingsChange};

/// The longest name and description Discord takes, in characters, and the
/// shortest name.
pub const NAME_LIMIT: usize = 100;
pub const NAME_LEAST: usize = 2;
pub const DESCRIPTION_LIMIT: usize = 300;

/// A text of a settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsText {
    Name,
    Description,
}

/// Server Profile, with its draft.
#[derive(Clone, Debug)]
pub struct ProfilePage {
    /// What Discord has.
    pub original: ServerProfile,
    pub name: String,
    pub description: String,
    pub icon: PictureEdit,
}

impl ProfilePage {
    pub fn new(original: ServerProfile) -> Self {
        Self {
            name: original.name.clone(),
            description: original.description.clone(),
            icon: PictureEdit::Keep,
            original,
        }
    }

    pub fn write(&mut self, field: SettingsText, text: String) {
        match field {
            SettingsText::Name => self.name = text,
            SettingsText::Description => self.description = text,
        }
    }

    pub fn undo(&mut self) {
        *self = Self::new(std::mem::take(&mut self.original));
    }

    /// Takes a name or icon changed elsewhere, unless the draft changed it.
    #[cfg(feature = "discord")]
    pub fn follow(&mut self, name: String, icon: Option<String>) {
        if self.name == self.original.name {
            self.name.clone_from(&name);
        }
        self.original.name = name;
        self.original.icon = icon;
    }

    /// The icon as it would be saved: its address, a new one's preview, or
    /// neither.
    pub fn icon(&self) -> (Option<&str>, Option<&Arc<Picture>>) {
        match &self.icon {
            PictureEdit::Keep => (self.original.icon.as_deref(), None),
            PictureEdit::Reset => (None, None),
            PictureEdit::New(picked) => (None, Some(&picked.preview)),
        }
    }

    /// Why the draft can't be saved as it is: a name too short or long, or
    /// a description too long, as Discord's client says it.
    pub fn problem(&self) -> Option<String> {
        let name = self.name.trim().chars().count();
        if !(NAME_LEAST..=NAME_LIMIT).contains(&name) {
            return Some(format!(
                "The server name must be between {NAME_LEAST} and {NAME_LIMIT} characters."
            ));
        }
        let description = self.description.trim().chars().count();
        (description > DESCRIPTION_LIMIT)
            .then(|| format!("The description can be up to {DESCRIPTION_LIMIT} characters."))
    }

    /// What saving would change; none when nothing does.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        let text = |written: &str, kept: &str| {
            let written = written.trim();
            (written != kept).then(|| written.to_owned())
        };
        let name = text(&self.name, &self.original.name);
        let description = text(&self.description, &self.original.description);
        let icon = match &self.icon {
            PictureEdit::Keep => None,
            PictureEdit::Reset => self.original.icon.is_some().then_some(None),
            PictureEdit::New(picked) => Some(Some(picked.clone())),
        };
        (name.is_some() || description.is_some() || icon.is_some()).then_some(
            ServerSettingsChange::Profile {
                name,
                description,
                icon,
            },
        )
    }
}
