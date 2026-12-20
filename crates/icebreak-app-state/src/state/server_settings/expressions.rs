//! Emoji and Stickers, as Discord's server settings have them: the
//! (the behaviour is in the admin area; this file holds the types)

#[cfg(feature = "discord")]
use super::*;
use icebreak_protocol::chat::{
    GuildSettings, PickedPicture, ServerEmoji, ServerSticker, StickerForm,
};

/// Each kind's emoji slots without boosts, and with `MORE_EMOJI`.
pub const EMOJI_SLOTS: usize = 50;
pub const MORE_EMOJI_SLOTS: usize = 200;
/// The slots by boost level when Discord doesn't send `premium_features`.
pub const LEVEL_EMOJI_SLOTS: [usize; 4] = [50, 100, 150, 250];
pub const EMOJI_NAME_LIMIT: usize = 32;

/// Sticker slots up to each boost level, and level 3's with
/// `MORE_STICKERS`; the boosts each level takes.
pub const STICKER_SLOTS: [usize; 4] = [5, 15, 30, 60];
pub const MORE_STICKER_SLOTS: usize = 120;
pub const LEVEL_BOOSTS: [u32; 4] = [0, 2, 7, 14];
pub const STICKER_NAME_LIMIT: usize = 30;
pub const STICKER_DESCRIPTION_LIMIT: usize = 100;
/// Discord's API takes up to 200 characters of related emoji.
pub const STICKER_TAGS_LIMIT: usize = 200;

pub const NO_SLOTS: &str =
    icebreak_text::i18n::later("This server does not have any open emoji slots!");

/// Something done on Emoji. Upload Emoji chooses a file, which
/// [`SettingsAction::PickServerPicture`] reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmojiInput {
    Rename {
        id: String,
        name: String,
    },
    Delete(String),
    /// The new emoji's name, as typed.
    Name(String),
    Finish,
    Cancel,
}

/// Something done on Stickers. Upload Sticker opens the form, whose file
/// [`SettingsAction::PickServerPicture`] reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StickerInput {
    Upload,
    Edit(String),
    Name(String),
    Tags(String),
    Description(String),
    Save,
    Cancel,
    Delete(String),
}

/// A new emoji, as its dialog has it.
#[derive(Clone, Debug, Default)]
pub struct EmojiUpload {
    pub picture: Option<PickedPicture>,
    pub name: String,
    pub saving: bool,
    pub error: Option<String>,
}

impl EmojiUpload {
    pub fn animated(&self) -> bool {
        self.picture
            .as_ref()
            .is_some_and(|picture| picture.mime == "image/gif")
    }
}

/// Emoji, as Discord sent them.
#[derive(Clone, Debug)]
pub struct EmojiPage {
    /// In Discord's order, oldest first.
    pub emojis: Vec<ServerEmoji>,
    pub settings: GuildSettings,
    pub upload: Option<EmojiUpload>,
    /// Requests sent whose answers haven't come: the list waits for the
    /// last, so one answer doesn't undo another's change.
    pub pending: usize,
    /// The snapshot's emoji when the list came: a new list means
    /// GUILD_EMOJIS_UPDATE, and the page asks again, as Discord's does.
    #[cfg(feature = "discord")]
    pub seen: Option<Arc<Vec<icebreak_discord_proto::ready::Emoji>>>,
}

impl EmojiPage {
    pub fn new(emojis: Vec<ServerEmoji>, settings: GuildSettings) -> Self {
        Self {
            emojis,
            settings,
            upload: None,
            pending: 0,
            #[cfg(feature = "discord")]
            seen: None,
        }
    }

    /// Each kind's slots, as Discord's client counts them.
    pub fn slots(&self) -> usize {
        let base = if self.settings.has("MORE_EMOJI") {
            MORE_EMOJI_SLOTS
        } else {
            EMOJI_SLOTS
        };
        let boosted = match self.settings.extra_emoji_slots {
            Some(extra) => EMOJI_SLOTS + usize::from(extra),
            None => LEVEL_EMOJI_SLOTS[usize::from(self.settings.premium_tier.min(3))],
        };
        base.max(boosted)
    }

    pub fn count(&self, animated: bool) -> usize {
        self.emojis
            .iter()
            .filter(|emoji| emoji.animated == animated)
            .count()
    }

    pub fn free(&self, animated: bool) -> usize {
        self.slots().saturating_sub(self.count(animated))
    }

    /// A list Discord sent, unless more answers are still to come.
    pub fn answered(&mut self, emojis: Option<Vec<ServerEmoji>>) {
        self.pending = self.pending.saturating_sub(1);
        if let Some(emojis) = emojis.filter(|_| self.pending == 0) {
            self.emojis = emojis;
        }
    }
}

/// A sticker's form, while it's open.
#[derive(Clone, Debug, Default)]
pub struct StickerDraft {
    /// The sticker edited; none for a new one.
    pub editing: Option<String>,
    pub form: StickerForm,
    pub file: Option<PickedPicture>,
    /// The chosen file's name.
    pub file_name: String,
    pub saving: bool,
    pub error: Option<String>,
}

impl StickerDraft {
    /// Whether it may be sent, as Discord's form decides: a name of 2 to
    /// 30, a related emoji, a description empty or of 2 to 100, and a file
    /// for a new one.
    pub fn ready(&self) -> bool {
        let form = &self.form;
        let name = form.name.trim().chars().count();
        let description = form.description.trim().chars().count();
        !self.saving
            && (2..=STICKER_NAME_LIMIT).contains(&name)
            && !form.tags.trim().is_empty()
            && (description == 0 || (2..=STICKER_DESCRIPTION_LIMIT).contains(&description))
            && (self.editing.is_some() || self.file.is_some())
    }
}

/// Stickers, as Discord sent them.
#[derive(Clone, Debug)]
pub struct StickersPage {
    /// In Discord's order, which fills the levels' slots.
    pub stickers: Vec<ServerSticker>,
    pub settings: GuildSettings,
    pub draft: Option<StickerDraft>,
    pub pending: usize,
}

/// A boost level's card on Stickers: the stickers in its slots, how many
/// it has, and whether the server's level unlocks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickerCard<'a> {
    pub level: usize,
    pub stickers: &'a [ServerSticker],
    pub slots: usize,
    pub unlocked: bool,
    /// The next sticker goes here.
    pub next: bool,
}

impl StickersPage {
    pub fn new(stickers: Vec<ServerSticker>, settings: GuildSettings) -> Self {
        Self {
            stickers,
            settings,
            draft: None,
            pending: 0,
        }
    }

    /// The server's boost level, which `MORE_STICKERS` takes to 3.
    pub fn level(&self) -> usize {
        if self.settings.has("MORE_STICKERS") {
            3
        } else {
            usize::from(self.settings.premium_tier.min(3))
        }
    }

    /// The slots up to `level`.
    pub fn up_to(&self, level: usize) -> usize {
        if level == 3 && self.settings.has("MORE_STICKERS") {
            MORE_STICKER_SLOTS
        } else {
            STICKER_SLOTS[level]
        }
    }

    pub fn slots(&self) -> usize {
        self.up_to(self.level())
    }

    pub fn full(&self) -> bool {
        self.stickers.len() >= self.slots()
    }

    /// Discord's four cards, Free Slots and Levels 1 to 3, each holding the
    /// stickers in its slots by their place in the list.
    pub fn cards(&self) -> Vec<StickerCard<'_>> {
        let level = self.level();
        let count = self.stickers.len();
        (0..4)
            .map(|card| {
                let start = if card == 0 { 0 } else { self.up_to(card - 1) };
                let end = self.up_to(card);
                let unlocked = card <= level;
                StickerCard {
                    level: card,
                    stickers: &self.stickers[start.min(count)..end.min(count)],
                    slots: end - start,
                    unlocked,
                    next: unlocked && (start..end).contains(&count),
                }
            })
            .collect()
    }

    /// A field of the open form, as typed, cut to its field's length.
    pub fn write(
        &mut self,
        field: fn(&mut StickerForm) -> &mut String,
        text: String,
        limit: usize,
    ) {
        if let Some(draft) = self.draft.as_mut().filter(|draft| !draft.saving) {
            *field(&mut draft.form) = text.chars().take(limit).collect();
        }
    }

    pub fn answered(&mut self, stickers: Option<Vec<ServerSticker>>) {
        self.pending = self.pending.saturating_sub(1);
        if let Some(stickers) = stickers.filter(|_| self.pending == 0) {
            self.follow(stickers);
        }
    }

    /// A new list, keeping who uploaded each sticker it already knew:
    /// GUILD_STICKERS_UPDATE doesn't say.
    pub fn follow(&mut self, mut stickers: Vec<ServerSticker>) {
        for sticker in stickers
            .iter_mut()
            .filter(|sticker| sticker.user_id.is_none())
        {
            if let Some(known) = self.stickers.iter().find(|known| known.id == sticker.id) {
                sticker.user_id = known.user_id.clone();
                sticker.user = known.user.clone();
            }
        }
        self.stickers = stickers;
    }
}

/// Whether this account may change an emoji or sticker uploaded by
/// `uploader`: any with Manage Expressions, its own with Create
/// Expressions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ExpressionRules<'a> {
    pub manage: bool,
    pub create: bool,
    pub me: Option<&'a str>,
}

impl ExpressionRules<'_> {
    pub fn may_change(&self, uploader: Option<&str>) -> bool {
        self.manage || (self.create && uploader.is_some() && uploader == self.me)
    }
}
