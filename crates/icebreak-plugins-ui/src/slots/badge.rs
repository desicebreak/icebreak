use super::*;

impl Badge {
    /// This badge and those after it, in the order they are drawn.
    pub fn all(&self) -> impl Iterator<Item = &Badge> {
        std::iter::once(self).chain(self.also.iter())
    }

    /// A plugin's answer, checked: a few characters on one line and a tone the
    /// theme knows, refused with the reason as a tree is.
    pub fn parse(value: &serde_json::Value) -> Result<Self, String> {
        let badge: icebreak_plugin_api::message::MemberBadge =
            serde_json::from_value(value.clone()).map_err(|error| error.to_string())?;
        if badge.also.len() >= BADGES_PER_ANSWER {
            return Err(format!("it has more than {BADGES_PER_ANSWER} badges"));
        }
        let mut first = Self::one(&badge)?;
        for next in &badge.also {
            if !next.also.is_empty() {
                return Err("a badge after another has none after it".to_owned());
            }
            first.also.push(Self::one(next)?);
        }
        Ok(first)
    }

    pub(super) fn one(badge: &icebreak_plugin_api::message::MemberBadge) -> Result<Self, String> {
        let text = badge.text.trim();
        let icon = if crate::ui::ICONS.contains(&badge.icon.as_str()) {
            badge.icon.clone()
        } else {
            String::new()
        };
        if text.is_empty() && icon.is_empty() && badge.images.is_empty() {
            return Err("its text is empty and it names no icon or picture".to_owned());
        }
        icebreak_plugin_api::message::BadgePicture::check_all(&badge.images)?;
        let look = icebreak_plugin_api::message::BadgeLook::named(
            &badge.look,
            &badge.tone,
            badge.colour.is_some(),
        )
        .ok_or_else(|| format!("its look `{}` isn't solid, tint or plain", badge.look))?;
        if text.chars().count() > BADGE_CHARS {
            return Err(format!("its text is longer than {BADGE_CHARS} characters"));
        }
        icebreak_plugin_api::text::check(text).map_err(|why| format!("its text: {why}"))?;
        let tone = match badge.tone.as_str() {
            "" => Tone::Normal,
            name => serde_json::from_value(serde_json::Value::String(name.to_owned()))
                .map_err(|_| format!("its tone `{name}` isn't one the theme knows"))?,
        };
        icebreak_plugin_api::text::check_colour("its colour", badge.colour.as_deref())?;
        icebreak_plugin_api::text::check_colour("its text colour", badge.text_colour.as_deref())?;
        Ok(Badge {
            text: text.to_owned(),
            tone,
            colour: badge
                .colour
                .as_deref()
                .and_then(icebreak_plugin_api::text::colour),
            text_colour: badge
                .text_colour
                .as_deref()
                .and_then(icebreak_plugin_api::text::colour),
            look,
            icon,
            images: badge.images.clone(),
            tooltip: badge
                .tooltip
                .chars()
                .filter(|letter| !letter.is_control() || *letter == '\n')
                .take(icebreak_plugin_api::message::Annotation::MAX_CHARS)
                .collect(),
            also: Vec::new(),
        })
    }
}

/// One plugin's badge for one person, with the plugin's index in the names;
/// `badge` is `None` for a person it answered for and badged nothing, which is
/// kept so scrolling back doesn't ask again.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Badged {
    pub(super) member: String,
    pub(super) plugin: usize,
    pub(super) badge: Option<Badge>,
    /// The plugin asked to be asked again (`ui.redecorate_members`): the badge
    /// still shows, and the member counts as not yet asked.
    pub(super) stale: bool,
}

/// A plugin's tree under one message.
#[derive(Clone, Debug, PartialEq)]
pub struct Decoration {
    pub message: String,
    pub plugin: usize,
    /// What the plugin draws under the row, when it drew something: a plugin
    /// that only filters a row answers a hide and no tree.
    pub tree: Option<Arc<Tree>>,
    /// The row is hidden from view, which `messages.filter` allows and which
    /// deletes nothing: turning the plugin off brings it back.
    pub hide: bool,
    /// The row's pictures and files are hidden, and its text is not.
    pub hide_media: bool,
    /// The row's pictures are covered until clicked.
    pub blur_media: bool,
    /// The row's embeds are hidden.
    pub hide_embeds: bool,
    /// The hidden row leaves a placeholder (see [`Hidden::collapse`]).
    pub collapse: bool,
    /// The line it adds under the text, and the styles it lays over its words.
    pub inline: Arc<Inline>,
}

/// What a plugin adds to a message's own text, checked where it arrived: a
/// line under it, and styles over words it already says. Neither reaches the
/// author, the time or Icebreak's own badges, and the interface draws both with
/// the plugin's name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub annotation: Option<icebreak_plugin_api::message::Annotation>,
    pub marks: Vec<icebreak_plugin_api::message::Mark>,
    /// Badges on the author's line.
    pub author: Vec<icebreak_plugin_api::message::AuthorBadge>,
    /// Small pictures set into the text.
    pub pictures: Vec<icebreak_plugin_api::message::InlinePicture>,
    /// Lines over its links and mentions on hover.
    pub tooltips: Vec<icebreak_plugin_api::message::LinkTip>,
    /// Emoji hidden or shown as something else.
    pub emoji: Vec<icebreak_plugin_api::message::EmojiSwap>,
    /// Words of its text shown as other words.
    pub replace: Vec<icebreak_plugin_api::message::TextReplace>,
    /// Pictures and words on its reaction chips.
    pub reactions: Vec<icebreak_plugin_api::message::ReactionChip>,
    /// What the cover over the row's pictures says, in place of "SPOILER";
    /// empty for the spoiler's own word.
    pub cover: String,
    /// Links whose previews (a card, a linked picture) are hidden.
    pub hide_links: Vec<String>,
    /// Links whose pictures show as the row's stickers.
    pub sticker_links: Vec<String>,
}

impl Inline {
    /// Nothing added to the text.
    pub fn is_empty(&self) -> bool {
        self.annotation.is_none()
            && self.marks.is_empty()
            && self.author.is_empty()
            && self.pictures.is_empty()
            && self.tooltips.is_empty()
            && self.emoji.is_empty()
            && self.replace.is_empty()
            && self.reactions.is_empty()
            && self.cover.is_empty()
            && self.hide_links.is_empty()
            && self.sticker_links.is_empty()
    }
}

/// What a plugin asked be kept out of sight for one message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hidden {
    pub row: bool,
    pub media: bool,
    /// Pictures covered, blurred, until the person clicks one.
    pub blur: bool,
    /// Link previews and bots' embeds hidden.
    pub embeds: bool,
    /// With `row`: the row leaves a muted "blocked message" line in its
    /// place, with Show Message, instead of vanishing.
    pub collapse: bool,
}

impl Hidden {
    /// Nothing hidden, or nothing left to hide.
    pub fn none(self) -> bool {
        !self.row && !self.media && !self.blur && !self.embeds
    }
}

/// How many toasts one plugin keeps at once: past it, its oldest goes.
pub const TOASTS_EACH: usize = 16;

/// One plugin's tree in one slot; `plugin` is its index in the names.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub plugin: usize,
    pub slot: Slot,
    pub tree: Arc<Tree>,
}

/// Every plugin's trees, and a count of changes per slot.
#[derive(Clone, Debug, Default)]
pub struct Slots {
    pub(super) names: Vec<PluginName>,
    pub(super) drawn: Vec<Drawn>,
    pub(super) changes: [u64; Slot::ALL.len()],
    /// The oldest first.
    pub(super) decorations: VecDeque<Decoration>,
    /// What is hidden for each message a decoration is kept for, summed over
    /// the plugins that answered about it, so the timeline asks once per row
    /// and does not walk the decorations kept. A message nothing is hidden for
    /// isn't here, so a timeline no plugin filters holds none of it.
    pub(super) hidden: HashMap<String, Hidden>,
    /// Messages whose placeholder the person clicked to show.
    pub(super) revealed: std::collections::HashSet<String>,
    /// What plugins hide changed since the timeline built its rows, which it
    /// takes when it builds them again; see [`Slots::take_hidden_changed`].
    pub(super) hidden_changed: bool,
    /// The messages whose decorations changed since the UI last took them.
    pub(super) decorated: Vec<String>,
    /// What plugins badge people in the member list with, the least recently
    /// asked about first.
    pub(super) badges: VecDeque<Badged>,
    /// The people whose badges changed since the UI last took them.
    pub(super) badged: Vec<String>,
    /// The plugins turned off where the person is now, by their place in the
    /// names: nothing they draw shows here but their own settings page.
    pub(super) off_here: Vec<usize>,
    /// What plugins mark the rail's places and the friends page's rows with.
    pub(super) places: crate::places::Places,
    /// What plugins ask of the picker, the suggestions and the like.
    pub(super) prefs: crate::prefs::Prefs,
    /// What plugins mark the channel list's rows with, by the room's id.
    pub(super) rows: HashMap<String, Vec<Marked>>,
    /// How many marks `rows` holds.
    pub(super) row_count: usize,
}
