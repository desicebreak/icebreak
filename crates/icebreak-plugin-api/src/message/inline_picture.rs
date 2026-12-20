use super::*;

/// Whether `url` is an `http` or `https` address with a host.
pub(super) fn web_address(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        !rest.is_empty()
            && !rest.starts_with(['/', '?', '#'])
            && url.len() <= 2048
            && !url.chars().any(char::is_whitespace)
    })
}

/// A tooltip's words: one line of 1 to [`Annotation::MAX_CHARS`] characters.
pub(super) fn check_tip(tip: &str) -> Result<(), String> {
    let count = tip.trim().chars().count();
    if count == 0 || count > Annotation::MAX_CHARS {
        return Err(format!("it is 1 to {} characters", Annotation::MAX_CHARS));
    }
    crate::text::check(tip).map_err(str::to_owned)
}

/// A small picture a plugin sets into a message's text, before or after words
/// it says or a person it mentions: an avatar beside a mention, a flag beside
/// a country's name.
///
/// ```json
/// { "src": "https://cdn.discordapp.com/avatars/1/a.png", "mention": "1", "round": true }
/// { "src": "emoji:1234", "text": "France", "after": true, "tooltip": "a flag" }
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InlinePicture {
    /// A Discord CDN address (`cdn.discordapp.com` or `media.discordapp.net`,
    /// fetched through Icebreak's own session) or `emoji:<id>` for a custom
    /// emoji's picture.
    pub src: String,
    /// The words it goes beside, every place the text says them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Or the person, by Discord id, whose mentions it goes beside.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mention: String,
    /// Or the role, by Discord id, whose mentions (`<@&id>`) it goes beside:
    /// the role's icon, as `servers.details` gives it, is what
    /// RoleMentionIcons sets there.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub role: String,
    /// After the words instead of before them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub after: bool,
    /// Drawn in a circle, as an avatar is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tooltip: String,
}

/// A custom emoji's picture by id, as Discord's CDN serves it.
pub(super) fn emoji_address(id: &str) -> Option<String> {
    (!id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit()))
        .then(|| format!("https://cdn.discordapp.com/emojis/{id}.webp?size=48"))
}

/// `src` as a picture Icebreak fetches through its own session: a Discord CDN
/// address as it is, `emoji:<id>` as the emoji's picture, anything else
/// `None`.
pub(super) fn discord_picture(src: &str) -> Option<String> {
    if let Some(id) = src.strip_prefix("emoji:") {
        return emoji_address(id);
    }
    let lower = src.to_ascii_lowercase();
    [
        "https://cdn.discordapp.com/",
        "https://media.discordapp.net/",
    ]
    .iter()
    .any(|host| lower.starts_with(host))
    .then(|| src.to_owned())
    .filter(|src| web_address(src))
}

/// What a plugin adds to one of a message's reaction chips: the pictures of
/// some of the people who reacted, drawn small and round after the count as
/// WhoReacted draws them, a few words after those, and a line on hover.
///
/// ```json
/// { "key": "👍", "avatars": ["https://cdn.discordapp.com/avatars/1/a.png"], "text": "+3", "tooltip": "Ada, Bob and 3 others" }
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReactionChip {
    /// The reaction, as the message's `reactions` name it: the emoji itself
    /// for a unicode one, `name:id` for a custom one.
    pub key: String,
    /// Pictures drawn in the chip, each a Discord CDN address or
    /// `emoji:<id>`, at most [`Self::MAX_AVATARS`], overlapping as a stack of
    /// avatars does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avatars: Vec<String>,
    /// A few words after the pictures ("+3"), at most [`Self::TEXT_CHARS`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// A line shown while the pointer is on the pictures: the names.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tooltip: String,
}

impl ReactionChip {
    /// The most chips one plugin adds to on one message.
    pub const MAX: usize = 20;
    /// The most pictures in one chip.
    pub const MAX_AVATARS: usize = 8;
    /// The most characters of a chip's words.
    pub const TEXT_CHARS: usize = 24;

    /// The addresses its pictures are fetched from, in order.
    pub fn addresses(&self) -> impl Iterator<Item = String> + '_ {
        self.avatars.iter().filter_map(|src| discord_picture(src))
    }

    /// A plugin's chips, checked: at most [`Self::MAX`], each naming a
    /// reaction, with pictures from Discord addresses, short words and a
    /// tooltip of one line.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let chips: Vec<ReactionChip> = serde_json::from_value(value.clone())
            .map_err(|error| format!("its reaction chips: {error}"))?;
        if chips.len() > Self::MAX {
            return Err(format!(
                "it decorated {} reactions, and a message takes {}",
                chips.len(),
                Self::MAX
            ));
        }
        for chip in &chips {
            if chip.key.is_empty() || chip.key.chars().count() > 64 {
                return Err("a reaction chip names the reaction by its key".to_owned());
            }
            if chip.avatars.len() > Self::MAX_AVATARS {
                return Err(format!(
                    "a reaction chip holds {} pictures at most",
                    Self::MAX_AVATARS
                ));
            }
            if let Some(src) = chip
                .avatars
                .iter()
                .find(|src| discord_picture(src).is_none())
            {
                return Err(format!(
                    "a reaction chip's picture `{src}` isn't a Discord address or emoji:<id>"
                ));
            }
            if chip.avatars.is_empty() && chip.text.is_empty() {
                return Err("a reaction chip adds pictures or words".to_owned());
            }
            if chip.text.chars().count() > Self::TEXT_CHARS {
                return Err("a reaction chip's words are too long".to_owned());
            }
            crate::text::check(&chip.text).map_err(|why| format!("a reaction chip: {why}"))?;
            if !chip.tooltip.is_empty() {
                check_tip(&chip.tooltip)
                    .map_err(|why| format!("a reaction chip's tooltip: {why}"))?;
            }
        }
        Ok(chips)
    }
}

impl InlinePicture {
    /// The most pictures one plugin sets into one message.
    pub const MAX: usize = 16;

    /// The address the picture is fetched from, or `None` for a source that
    /// isn't Discord's.
    pub fn address(&self) -> Option<String> {
        discord_picture(&self.src)
    }

    /// A plugin's pictures, checked: at most [`Self::MAX`], each from a
    /// Discord address and beside either some words or a mention.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let pictures: Vec<InlinePicture> = serde_json::from_value(value.clone())
            .map_err(|error| format!("its inline pictures: {error}"))?;
        if pictures.len() > Self::MAX {
            return Err(format!(
                "it set {} pictures, and a message takes {}",
                pictures.len(),
                Self::MAX
            ));
        }
        for picture in &pictures {
            if picture.address().is_none() {
                return Err(format!(
                    "an inline picture's src `{}` isn't a Discord address or emoji:<id>",
                    picture.src
                ));
            }
            let beside = [&picture.text, &picture.mention, &picture.role]
                .iter()
                .filter(|beside| !beside.is_empty())
                .count();
            if beside != 1 {
                return Err(
                    "an inline picture goes beside text, a mention or a role, one of them"
                        .to_owned(),
                );
            }
            if picture.text.chars().count() > Mark::MAX_CHARS {
                return Err("an inline picture's words are too long".to_owned());
            }
            crate::text::check(&picture.text).map_err(|why| format!("an inline picture: {why}"))?;
            if !picture.tooltip.is_empty() {
                check_tip(&picture.tooltip)
                    .map_err(|why| format!("an inline picture's tooltip: {why}"))?;
            }
        }
        Ok(pictures)
    }
}

/// A line shown while the pointer is over a link or a mention in a message:
/// where a short link really goes, who someone is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkTip {
    /// The address the message links to, as it says it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub link: String,
    /// Or the person, by Discord id, whose mentions it is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mention: String,
    pub text: String,
}

impl LinkTip {
    /// The most tooltips one plugin gives one message.
    pub const MAX: usize = 16;

    /// A plugin's tooltips, checked: at most [`Self::MAX`], each for a link
    /// or a mention, one line of 1 to [`Annotation::MAX_CHARS`] characters.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let tips: Vec<LinkTip> = serde_json::from_value(value.clone())
            .map_err(|error| format!("its link tooltips: {error}"))?;
        if tips.len() > Self::MAX {
            return Err(format!(
                "it gave {} tooltips, and a message takes {}",
                tips.len(),
                Self::MAX
            ));
        }
        for tip in &tips {
            if tip.link.is_empty() == tip.mention.is_empty() {
                return Err("a link tooltip is for either a link or a mention".to_owned());
            }
            check_tip(&tip.text).map_err(|why| format!("a link tooltip: {why}"))?;
        }
        Ok(tips)
    }
}

/// One emoji hidden from a message's text, or shown as something else.
///
/// ```json
/// Words of a message's text a plugin shows as other words, on this screen
/// only: the message stays as it was sent, for everyone. Each `from` is found
/// in the text as Discord holds it, every time it appears, and shown as `to`,
/// which may be markdown and may be empty.
///
/// ```json
/// { "from": "https://example.com/?utm_source=x", "to": "https://example.com/" }
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextReplace {
    pub from: String,
    #[serde(default)]
    pub to: String,
}

impl TextReplace {
    /// The most replacements one plugin makes in one message.
    pub const MAX: usize = 32;
    /// The longest `from`, in characters.
    pub const FROM_CHARS: usize = 500;
    /// The longest `to`, in characters: a message's own length.
    pub const TO_CHARS: usize = 4000;

    /// A plugin's replacements, checked: at most [`Self::MAX`], each with
    /// words to find, and nothing invisible put in their place.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let all: Vec<TextReplace> = serde_json::from_value(value.clone())
            .map_err(|error| format!("its replacements: {error}"))?;
        if all.len() > Self::MAX {
            return Err(format!(
                "it replaced {} pieces of a message, and a message takes {}",
                all.len(),
                Self::MAX
            ));
        }
        all.into_iter()
            .map(|each| {
                if each.from.is_empty() || each.from.chars().count() > Self::FROM_CHARS {
                    return Err(format!(
                        "a replacement's `from` is 1 to {} characters",
                        Self::FROM_CHARS
                    ));
                }
                if each.to.chars().count() > Self::TO_CHARS {
                    return Err(format!(
                        "a replacement's `to` is at most {} characters",
                        Self::TO_CHARS
                    ));
                }
                Ok(TextReplace {
                    to: crate::text::strip(&each.to),
                    from: each.from,
                })
            })
            .collect()
    }

    /// `text` with every replacement made, in order; the text itself when
    /// none finds anything.
    pub fn apply<'a>(text: &'a str, all: &[&TextReplace]) -> std::borrow::Cow<'a, str> {
        let mut out = std::borrow::Cow::Borrowed(text);
        for each in all {
            if out.contains(each.from.as_str()) {
                out = std::borrow::Cow::Owned(out.replace(each.from.as_str(), &each.to));
            }
        }
        out
    }
}

/// The most links one plugin names in one message for `hide_links` or
/// `sticker_links`.
pub const MAX_LINKS: usize = 16;

/// The longest link it may name.
pub const LINK_CHARS: usize = 2048;

/// A plugin's `hide_links` or `sticker_links`, checked: at most
/// [`MAX_LINKS`] web addresses (`http` or `https`), each one line.
pub fn check_links(value: &serde_json::Value) -> Result<Vec<String>, String> {
    let links: Vec<String> =
        serde_json::from_value(value.clone()).map_err(|error| format!("its links: {error}"))?;
    if links.len() > MAX_LINKS {
        return Err(format!(
            "it named {} links of a message, and a message takes {MAX_LINKS}",
            links.len()
        ));
    }
    for link in &links {
        let web = link.starts_with("https://") || link.starts_with("http://");
        if !web || link.chars().count() > LINK_CHARS || link.chars().any(char::is_whitespace) {
            return Err(format!("`{link}` isn't a web address of one line"));
        }
    }
    Ok(links)
}

/// { "emoji": "\u2764" }
/// { "emoji": ":kekw:", "with": "lol" }
/// { "emoji": "1234", "with_emoji": "5678" }
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EmojiSwap {
    /// A custom emoji's id or `:name:`, or a Unicode emoji as it is typed.
    pub emoji: String,
    /// Text in its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with: Option<String>,
    /// Or another custom emoji's picture in its place, by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub with_emoji: Option<String>,
}

impl EmojiSwap {
    /// The most emoji one plugin swaps in one message.
    pub const MAX: usize = 64;
    /// The longest text an emoji becomes.
    pub const MAX_CHARS: usize = 32;

    /// The custom emoji it names by id, when it names one so.
    pub fn id(&self) -> Option<&str> {
        let id = self.emoji.as_str();
        (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
    }

    /// The picture's address of `with_emoji`, when it has one.
    pub fn replacement(&self) -> Option<String> {
        emoji_address(self.with_emoji.as_deref()?)
    }

    /// A plugin's swaps, checked: at most [`Self::MAX`], each naming an emoji
    /// and becoming nothing, a few words or another custom emoji.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let swaps: Vec<EmojiSwap> =
            serde_json::from_value(value.clone()).map_err(|error| format!("its emoji: {error}"))?;
        if swaps.len() > Self::MAX {
            return Err(format!(
                "it swapped {} emoji, and a message takes {}",
                swaps.len(),
                Self::MAX
            ));
        }
        for swap in &swaps {
            let count = swap.emoji.chars().count();
            if count == 0 || count > Mark::MAX_CHARS {
                return Err("an emoji swap names an emoji".to_owned());
            }
            crate::text::check(&swap.emoji).map_err(|why| format!("an emoji swap: {why}"))?;
            if swap.with.is_some() && swap.with_emoji.is_some() {
                return Err("an emoji becomes text or another emoji, not both".to_owned());
            }
            if let Some(with) = &swap.with {
                if with.chars().count() > Self::MAX_CHARS {
                    return Err(format!(
                        "an emoji becomes at most {} characters",
                        Self::MAX_CHARS
                    ));
                }
                crate::text::check(with).map_err(|why| format!("an emoji swap: {why}"))?;
            }
            if swap.with_emoji.is_some() && swap.replacement().is_none() {
                return Err("an emoji swap's with_emoji is a custom emoji's id".to_owned());
            }
        }
        Ok(swaps)
    }
}
