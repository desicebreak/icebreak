use super::*;

impl SwitcherPending {
    /// The most places a plugin is shown: the first rows of the list, which
    /// are the ones a person reads.
    pub const MAX_PLACES: usize = 50;
    /// The longest search a plugin is shown, in characters.
    pub const MAX_QUERY: usize = 100;

    /// The ids of `answer`'s places, in its order, when it is a reordering of
    /// some of these places and nothing else: none added, none twice.
    pub fn reordered(&self, answer: &SwitcherPending) -> Option<Vec<String>> {
        if answer.query != self.query {
            return None;
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut order = Vec::with_capacity(answer.places.len());
        for place in &answer.places {
            if !self.places.iter().any(|given| given.id == place.id) || !seen.insert(&place.id) {
                return None;
            }
            order.push(place.id.clone());
        }
        Some(order)
    }
}

/// An outgoing message, as a hook may change it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub room: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub attachments: Vec<AttachmentView>,
    /// For a reply: whether it pings the person it replies to, as the
    /// reply bar's switch says; a hook's answer sets it either way (`true`
    /// pings, `false` doesn't). None for a message that replies to nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_ping: Option<bool>,
    /// For a sticker the person picked, which goes as a message of its own:
    /// its Discord id, and `body` empty. An answer may leave it out
    /// (`[]`), and the message is then `body` alone, as Discord's
    /// `sticker_ids` emptied; it can't add one. None for a message typed in
    /// the composer, and in an answer that doesn't say, which keeps the
    /// draft's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stickers: Option<Vec<String>>,
    /// The custom emoji in `body` this account can't use where it is
    /// sending: another server's without Nitro (or without Use External
    /// Emojis there), an animated one without Nitro, or one its server's
    /// boosts no longer cover. Only while a plugin asked the picker to offer
    /// them (`ui.picker_options` `locked_emoji`); each is written in `body`
    /// as Discord's `<:name:id>` (`<a:name:id>` animated) for the plugin to
    /// replace. Icebreak's, not the plugin's: an answer can't change it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked_emoji: Vec<LockedEmoji>,
    /// Of `stickers`, those this account can't send where it is: another
    /// server's without Nitro (or without Use External Stickers there), or
    /// one its server's boosts no longer cover. Only while a plugin asked
    /// the picker to offer them (`locked_stickers`). Icebreak's: an answer
    /// can't change it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked_stickers: Vec<LockedSticker>,
    /// With `locked_emoji` or `locked_stickers`: whether links sent where it
    /// goes show their previews (Discord's Embed Links, always in a DM), and
    /// whether files may go with a message there (Attach Files). Icebreak's:
    /// an answer can't change them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embed_links: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach_files: Option<bool>,
}

/// A custom emoji a draft carries that this account can't use where it
/// goes ([`Draft::locked_emoji`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedEmoji {
    /// Its Discord id and name, as `<:name:id>` writes them.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub animated: bool,
    /// The server it is from, by its Discord id.
    #[serde(default)]
    pub server: String,
}

/// A sticker a draft carries that this account can't send where it goes
/// ([`Draft::locked_stickers`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedSticker {
    pub id: String,
    pub name: String,
    /// Discord's `format_type`: 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    #[serde(default)]
    pub format: u64,
    /// The server it is from, by its Discord id.
    #[serde(default)]
    pub server: String,
}

impl Draft {
    /// The most locked emoji or stickers a draft names.
    pub const MAX_LOCKED: usize = 200;

    /// `self`, a plugin's answer to `asked`, with what Icebreak said of the
    /// draft kept as it said it: the locked emoji and stickers, the
    /// permissions, and the stickers, which an answer may leave out but
    /// not add to, nor bring to a draft that had none.
    pub fn answered(&mut self, asked: &Draft) {
        self.locked_emoji.clone_from(&asked.locked_emoji);
        self.locked_stickers.clone_from(&asked.locked_stickers);
        self.embed_links = asked.embed_links;
        self.attach_files = asked.attach_files;
        self.stickers = match (self.stickers.take(), &asked.stickers) {
            (_, None) => None,
            (None, Some(given)) => Some(given.clone()),
            (Some(kept), Some(given)) => Some(
                given
                    .iter()
                    .filter(|id| kept.contains(id))
                    .cloned()
                    .collect(),
            ),
        };
    }
}

/// A file on its way up, as a hook may rename or strip it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentPending {
    pub room: String,
    pub name: String,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// The number `uploads.read`, `uploads.write`, `uploads.finish` and
    /// `http.fetch`'s `body_upload` name this file by, while it is held.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub upload: u64,
    /// In an answer: the plugin keeps the file to work on, and says what goes
    /// with `uploads.finish`. The composer goes on without it meanwhile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
}

pub(super) fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// A hook's question to one plugin.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HookRequest {
    pub hook: HookKind,
    pub subject: HookSubject,
}

/// What a plugin answers.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[allow(
    clippy::large_enum_variant,
    reason = "one answer per chain step, made and read once: a boxed subject would cost every reader a dereference for nothing"
)]
pub enum HookOutcome {
    /// It touched nothing, or doesn't handle this hook. The chain moves on.
    Unchanged,
    /// The new subject; the next plugin in the chain sees this one.
    Changed(HookSubject),
    /// Stop the send. Honoured only from a plugin whose manifest says
    /// `"on_failure": "block"`, which needs `messages.intercept`; from any
    /// other it is the fail-open answer and the message goes as it was.
    Block { reason: String },
}

/// A typing indicator about to be sent.
///
/// There is nothing in it to change: a plugin either lets it go or withholds
/// it, which is what `typing.intercept` is for. The room is there so a plugin
/// can tell one conversation from another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypingPending {
    pub room: String,
}

impl HookOutcome {
    /// The subject to carry forward, if this answer changed it.
    pub fn subject(&self) -> Option<&HookSubject> {
        match self {
            HookOutcome::Changed(subject) => Some(subject),
            HookOutcome::Unchanged | HookOutcome::Block { .. } => None,
        }
    }

    /// Whether this answer stops the send.
    pub fn blocks(&self) -> bool {
        matches!(self, HookOutcome::Block { .. })
    }
}
