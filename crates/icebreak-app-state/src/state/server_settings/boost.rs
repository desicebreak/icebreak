//! Boost Perks: the banner, the invite background and the boost progress
//! (the behaviour is in the admin area; this file holds the types)

use crate::state::PictureEdit;
use icebreak_model::chat::Picture;
use icebreak_protocol::chat::{GuildSettings, ServerPicture, ServerSettingsChange};
use std::sync::Arc;

/// Boost Perks, with its draft.
#[derive(Clone, Debug)]
pub struct BoostPage {
    /// What Discord has.
    pub original: GuildSettings,
    pub banner: PictureEdit,
    pub splash: PictureEdit,
    pub progress_bar: bool,
    /// The custom invite link's code, as typed; empty for none.
    pub vanity: String,
}

/// The boost level that unlocks a custom invite link.
pub const VANITY_LEVEL: u8 = 3;
const VANITY_LENGTH: std::ops::RangeInclusive<usize> = 2..=25;

impl BoostPage {
    pub fn new(original: GuildSettings) -> Self {
        Self {
            banner: PictureEdit::Keep,
            splash: PictureEdit::Keep,
            progress_bar: original.progress_bar,
            vanity: original.vanity.clone().unwrap_or_default(),
            original,
        }
    }

    /// Whether the server's level unlocks a picture: an invite background
    /// at level 1 (`INVITE_SPLASH`), a banner at 2 (`BANNER`).
    pub fn unlocked(&self, kind: ServerPicture) -> bool {
        let settings = &self.original;
        match kind {
            ServerPicture::Icon | ServerPicture::RoleIcon => true,
            ServerPicture::Emoji | ServerPicture::Sticker | ServerPicture::Webhook => false,
            ServerPicture::Splash => settings.premium_tier >= 1 || settings.has("INVITE_SPLASH"),
            ServerPicture::Banner => settings.premium_tier >= 2 || settings.has("BANNER"),
        }
    }

    /// Whether the server may have a custom invite link (`VANITY_URL`).
    pub fn vanity_unlocked(&self) -> bool {
        self.original.premium_tier >= VANITY_LEVEL || self.original.has("VANITY_URL")
    }

    /// Writes the link's code, without the address before it, as pasting
    /// the whole link would bring. A server that lost its level may only
    /// clear its link.
    pub fn write_vanity(&mut self, text: &str) {
        let text = text.trim();
        let code = text.rsplit('/').next().unwrap_or(text);
        if self.vanity_unlocked() || code.is_empty() {
            self.vanity = code.chars().take(*VANITY_LENGTH.end()).collect();
        }
    }

    /// Why the draft can't be saved as it is.
    pub fn problem(&self) -> Option<String> {
        let code = &self.vanity;
        let fits = VANITY_LENGTH.contains(&code.len())
            && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        (!code.is_empty() && !fits && self.vanity_changed()).then(|| {
            icebreak_text::i18n::tr("A custom link is 2 to 25 letters, numbers or hyphens.")
                .to_owned()
        })
    }

    fn vanity_changed(&self) -> bool {
        self.vanity != self.original.vanity.as_deref().unwrap_or_default()
    }

    /// Whether it may be animated: a banner at level 3
    /// (`ANIMATED_BANNER`); an invite background never.
    pub fn animated(&self, kind: ServerPicture) -> bool {
        let settings = &self.original;
        match kind {
            ServerPicture::Banner => settings.premium_tier >= 3 || settings.has("ANIMATED_BANNER"),
            ServerPicture::Icon
            | ServerPicture::Splash
            | ServerPicture::RoleIcon
            | ServerPicture::Emoji
            | ServerPicture::Sticker
            | ServerPicture::Webhook => false,
        }
    }

    pub fn edit(&mut self, kind: ServerPicture) -> Option<&mut PictureEdit> {
        match kind {
            ServerPicture::Banner => Some(&mut self.banner),
            ServerPicture::Splash => Some(&mut self.splash),
            ServerPicture::Icon
            | ServerPicture::RoleIcon
            | ServerPicture::Emoji
            | ServerPicture::Sticker
            | ServerPicture::Webhook => None,
        }
    }

    /// The banner or background as it would be saved: its address, a new
    /// one's preview, or neither.
    pub fn picture(&self, kind: ServerPicture) -> (Option<&str>, Option<&Arc<Picture>>) {
        let (edit, kept) = match kind {
            ServerPicture::Banner => (&self.banner, self.original.banner.as_deref()),
            ServerPicture::Splash => (&self.splash, self.original.splash.as_deref()),
            ServerPicture::Icon
            | ServerPicture::RoleIcon
            | ServerPicture::Emoji
            | ServerPicture::Sticker
            | ServerPicture::Webhook => return (None, None),
        };
        match edit {
            PictureEdit::Keep => (kept, None),
            PictureEdit::Reset => (None, None),
            PictureEdit::New(picked) => (None, Some(&picked.preview)),
        }
    }

    /// Takes what changed elsewhere, unless the draft changed it.
    pub fn follow(&mut self, settings: GuildSettings) {
        if self.progress_bar == self.original.progress_bar {
            self.progress_bar = settings.progress_bar;
        }
        if !self.vanity_changed() {
            self.vanity = settings.vanity.clone().unwrap_or_default();
        }
        self.original = settings;
    }

    /// What saving would change; none when nothing does.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        let picture = |edit: &PictureEdit, kept: &Option<String>| match edit {
            PictureEdit::Keep => None,
            PictureEdit::Reset => kept.is_some().then_some(None),
            PictureEdit::New(picked) => Some(Some(picked.clone())),
        };
        let banner = picture(&self.banner, &self.original.banner);
        let splash = picture(&self.splash, &self.original.splash);
        let progress_bar =
            (self.progress_bar != self.original.progress_bar).then_some(self.progress_bar);
        let rest = (banner.is_some() || splash.is_some() || progress_bar.is_some()).then_some(
            ServerSettingsChange::Guild {
                system_channel: None,
                system_flags: None,
                default_notifications: None,
                afk_channel: None,
                afk_timeout: None,
                banner,
                splash,
                progress_bar,
                verification_level: None,
                explicit_content_filter: None,
                features: None,
                widget: None,
            },
        );
        if !self.vanity_changed() {
            return rest;
        }
        Some(ServerSettingsChange::Vanity {
            code: (!self.vanity.is_empty()).then(|| self.vanity.clone()),
            rest: rest.map(Box::new),
        })
    }
}
