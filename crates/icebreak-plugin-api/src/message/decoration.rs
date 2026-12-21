use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decoration {
    /// The widget tree to draw under the row, when the plugin drew one.
    pub tree: Option<serde_json::Value>,
    /// Hide the whole row from view.
    pub hide: bool,
    /// Hide the row's pictures and files.
    pub hide_media: bool,
    /// Cover the row's pictures, blurred, until the person clicks one, as a
    /// spoiler is: what BlurNSFW does. Needs `messages.filter` too.
    pub blur_media: bool,
    /// What the cover says, in place of a spoiler's "SPOILER" ("NSFW",
    /// "Sensitive"): 24 characters at most, with `blur_media`.
    pub blur_label: String,
    /// With `hide`: leave a muted "blocked message" line in the row's place,
    /// with Show Message, as Discord does for a blocked person's message.
    pub collapse: bool,
    /// Hide the row's link previews and bots' embeds, for the person alone:
    /// `messages.filter` too.
    pub hide_embeds: bool,
    /// A line under the text, as the plugin wrote it: checked by the parent
    /// with [`Annotation::check`].
    pub annotation: Option<serde_json::Value>,
    /// Styles over words of the text, as the plugin wrote them: checked by the
    /// parent with [`Mark::check_all`].
    pub marks: Option<serde_json::Value>,
    /// Small badges on the author's line, after the name, as the plugin wrote
    /// them: checked by the parent with [`AuthorBadge::check_all`].
    pub author: Option<serde_json::Value>,
    /// Small pictures set into the text, as the plugin wrote them: checked by
    /// the parent with [`InlinePicture::check_all`].
    pub pictures: Option<serde_json::Value>,
    /// Lines over the message's links and mentions on hover: checked with
    /// [`LinkTip::check_all`].
    pub tooltips: Option<serde_json::Value>,
    /// Emoji hidden or shown as something else: checked with
    /// [`EmojiSwap::check_all`].
    pub emoji: Option<serde_json::Value>,
    /// Words of the text shown as other words, on this screen only: checked
    /// with [`TextReplace::check_all`]. Needs `messages.filter` too.
    pub replace: Option<serde_json::Value>,
    /// Pictures and words added to the message's reaction chips (who
    /// reacted): checked with [`ReactionChip::check_all`].
    pub reactions: Option<serde_json::Value>,
    /// Links of the message whose previews (a card, or a linked picture) are
    /// hidden for the person alone, as FakeNitro hides an emoji link's
    /// picture: checked with [`check_links`]. Needs `messages.filter` too.
    pub hide_links: Option<serde_json::Value>,
    /// Links of the message whose pictures show as its stickers, on their own
    /// at a sticker's size, rather than as linked pictures: checked with
    /// [`check_links`]. Needs `messages.filter` too.
    pub sticker_links: Option<serde_json::Value>,
}

impl Decoration {
    /// What a plugin's answer means, or `None` when it is not an answer at all.
    ///
    /// A bare object with `rows` is a tree, as it always was; `null`, or nothing,
    /// draws nothing and hides nothing.
    pub fn parse(answer: serde_json::Value) -> Option<Self> {
        if answer.is_null() {
            return None;
        }
        let object = answer.as_object()?;
        if object.contains_key("rows") {
            return Some(Decoration {
                tree: Some(answer),
                ..Decoration::default()
            });
        }
        let flag = |field: &str| object.get(field).and_then(serde_json::Value::as_bool);
        let present = |field: &str| object.get(field).filter(|value| !value.is_null()).cloned();
        let decoration = Decoration {
            tree: present("tree"),
            hide: flag("hide").unwrap_or(false),
            hide_media: flag("hide_media").unwrap_or(false),
            blur_media: flag("blur_media").unwrap_or(false),
            collapse: flag("collapse").unwrap_or(false),
            blur_label: object
                .get("blur_label")
                .and_then(serde_json::Value::as_str)
                .map(|words| {
                    words
                        .chars()
                        .filter(|character| !character.is_control())
                        .take(BLUR_LABEL_CHARS)
                        .collect::<String>()
                        .trim()
                        .to_owned()
                })
                .unwrap_or_default(),
            hide_embeds: flag("hide_embeds").unwrap_or(false),
            annotation: present("annotation"),
            marks: present("marks"),
            author: present("author"),
            pictures: present("pictures"),
            tooltips: present("tooltips"),
            emoji: present("emoji"),
            replace: present("replace"),
            reactions: present("reactions"),
            hide_links: present("hide_links"),
            sticker_links: present("sticker_links"),
        };
        if decoration.tree.is_none()
            && !decoration.hide
            && !decoration.hide_media
            && !decoration.blur_media
            && !decoration.hide_embeds
            && decoration.annotation.is_none()
            && decoration.marks.is_none()
            && decoration.author.is_none()
            && decoration.pictures.is_none()
            && decoration.tooltips.is_none()
            && decoration.emoji.is_none()
            && decoration.replace.is_none()
            && decoration.reactions.is_none()
            && decoration.hide_links.is_none()
            && decoration.sticker_links.is_none()
        {
            return None;
        }
        Some(decoration)
    }
}

/// A line a plugin adds under a message's text: a translation, a tag, a
/// summary. Drawn on its own line with the plugin's name before it, so it
/// never reads as part of what the author wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Annotation {
    pub text: String,
    /// `normal`, `muted`, `accent`, `success` or `warning`; never `danger`,
    /// which is Icebreak's own.
    #[serde(default)]
    pub tone: String,
    /// A colour of its own, `#rrggbb`, in place of the tone's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
}

impl Annotation {
    /// The longest annotation, in characters: a sentence or a short
    /// translation, not a second message.
    pub const MAX_CHARS: usize = 280;

    /// The tones an annotation may take.
    pub const TONES: [&str; 5] = ["normal", "muted", "accent", "success", "warning"];
    /// The tones of a status's dot, which a badge may wear besides those.
    pub const STATUS_TONES: [&str; 3] = ["status_online", "status_idle", "status_dnd"];

    /// A plugin's annotation, checked: one line of at most
    /// [`Self::MAX_CHARS`] characters, nothing that hides or turns text, and a
    /// tone from [`Self::TONES`].
    pub fn check(value: &serde_json::Value) -> Result<Self, String> {
        let mut annotation: Annotation = serde_json::from_value(value.clone())
            .map_err(|error| format!("its annotation: {error}"))?;
        let text = annotation.text.trim();
        if text.is_empty() {
            return Err("its annotation is empty".to_owned());
        }
        if text.chars().count() > Self::MAX_CHARS {
            return Err(format!(
                "its annotation is longer than {} characters",
                Self::MAX_CHARS
            ));
        }
        crate::text::check(text).map_err(|why| format!("its annotation: {why}"))?;
        crate::text::check_colour("its annotation's colour", annotation.colour.as_deref())?;
        annotation.text = text.to_owned();
        if annotation.tone.is_empty() {
            "muted".clone_into(&mut annotation.tone);
        }
        if !Self::TONES.contains(&annotation.tone.as_str()) {
            return Err(format!(
                "its annotation's tone `{}` isn't one of {}",
                annotation.tone,
                Self::TONES.join(", ")
            ));
        }
        Ok(annotation)
    }
}

/// A small badge a plugin puts on a message's author line, after the name:
/// what MoreUserTags and ShowBadgesInChat draw there.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AuthorBadge {
    /// Left out when the badge is an icon or pictures alone.
    #[serde(default)]
    pub text: String,
    /// One of [`Annotation::TONES`]; `accent` when left out.
    #[serde(default)]
    pub tone: String,
    /// A word on hover, as a badge's description.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tooltip: String,
    /// A colour of its own, `#rrggbb`, in place of the tone's: the badge's
    /// ground and, unless `text_colour` says, its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_colour: Option<String>,
    /// How it is drawn ([`BadgeLook`]): `solid`, `tint` or `plain`; left out,
    /// solid in a coloured tone or a colour of its own, plain in `normal` or
    /// `muted`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// One of Icebreak's icons by name (`ui::ICONS`) before its words; with
    /// no words, the icon alone, as a role's icon beside a name. An unknown
    /// name is left out.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// Pictures from the web after the words (ShowBadgesInChat's profile
    /// badges), each its own small picture with its own words on hover.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<BadgePicture>,
}

/// One picture on a badge: a Discord CDN address (drawn through Icebreak's own
/// picture store, as an avatar is), or an `https://` address on a host the
/// plugin's manifest lists with `images.web`. What Discord's profile badges
/// and a role's icon are drawn as.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BadgePicture {
    pub src: String,
    /// What it says on hover, as the badge's description (`Early Supporter`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tooltip: String,
}

impl BadgePicture {
    /// The most pictures one badge holds: a name has room for a few.
    pub const MAX: usize = 24;
    /// The longest hover line.
    pub const TOOLTIP_CHARS: usize = 120;

    /// A badge's pictures, checked: at most [`Self::MAX`], each an `https://`
    /// address and a line of words.
    pub fn check_all(pictures: &[Self]) -> Result<(), String> {
        if pictures.len() > Self::MAX {
            return Err(format!(
                "it put {} pictures on a badge, which takes {}",
                pictures.len(),
                Self::MAX
            ));
        }
        for picture in pictures {
            if !picture.src.starts_with("https://") || picture.src.len() > 2048 {
                return Err("a badge's picture is an https:// address".to_owned());
            }
            if picture.tooltip.chars().count() > Self::TOOLTIP_CHARS {
                return Err("a badge picture's words are too long".to_owned());
            }
            crate::text::check(&picture.tooltip)
                .map_err(|why| format!("a badge picture's words: {why}"))?;
        }
        Ok(())
    }
}

/// How a plugin's badge is drawn, each as one of Icebreak's own: `Solid` is
/// the APP tag's face (a ground in its colour, white bold words), `Tint` a
/// faint ground of its colour with its words in it, `Plain` its words alone in
/// its colour, as the time after a name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BadgeLook {
    #[default]
    Solid,
    Tint,
    Plain,
}

impl BadgeLook {
    /// The look a badge names, or the one its tone gives when it names none:
    /// plain in `normal` and `muted`, which are words rather than tags, solid
    /// otherwise. `None` for a name that isn't one.
    pub fn named(look: &str, tone: &str, coloured: bool) -> Option<Self> {
        Some(match look {
            "solid" => Self::Solid,
            "tint" => Self::Tint,
            "plain" => Self::Plain,
            "" if !coloured && matches!(tone, "" | "normal" | "muted") => Self::Plain,
            "" => Self::Solid,
            _ => return None,
        })
    }
}

impl AuthorBadge {
    /// The most a plugin puts on one author line.
    pub const MAX_BADGES: usize = 4;
    /// The longest badge, in characters: a tag, not a sentence.
    pub const MAX_CHARS: usize = 24;

    /// A plugin's badges, checked: at most [`Self::MAX_BADGES`], each one line
    /// of 1 to [`Self::MAX_CHARS`] characters in one of the annotation tones.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let mut badges: Vec<AuthorBadge> = serde_json::from_value(value.clone())
            .map_err(|error| format!("its author badges: {error}"))?;
        if badges.len() > Self::MAX_BADGES {
            return Err(format!(
                "it put {} badges on an author line, which takes {}",
                badges.len(),
                Self::MAX_BADGES
            ));
        }
        for badge in &mut badges {
            badge.text = badge.text.trim().to_owned();
            let count = badge.text.chars().count();
            // An icon alone is a badge too, its words its tooltip.
            if (count == 0 && badge.icon.is_empty() && badge.images.is_empty())
                || count > Self::MAX_CHARS
            {
                return Err(format!(
                    "an author badge is 1 to {} characters, an icon or pictures",
                    Self::MAX_CHARS
                ));
            }
            BadgePicture::check_all(&badge.images)?;
            if BadgeLook::named(&badge.look, "", false).is_none() {
                return Err(format!(
                    "an author badge's look `{}` isn't solid, tint or plain",
                    badge.look
                ));
            }
            crate::text::check(&badge.text).map_err(|why| format!("an author badge: {why}"))?;
            if badge.tooltip.chars().count() > Annotation::MAX_CHARS {
                return Err("an author badge's tooltip is too long".to_owned());
            }
            crate::text::check_colour("an author badge's colour", badge.colour.as_deref())?;
            crate::text::check_colour(
                "an author badge's text colour",
                badge.text_colour.as_deref(),
            )?;
            if badge.tone.is_empty() {
                "accent".clone_into(&mut badge.tone);
            }
            // A badge may be red too, or a status's colour, as a member badge may.
            if !Annotation::TONES.contains(&badge.tone.as_str())
                && badge.tone != "danger"
                && !Annotation::STATUS_TONES.contains(&badge.tone.as_str())
            {
                return Err(format!("an author badge's tone `{}` isn't one", badge.tone));
            }
        }
        Ok(badges)
    }
}

/// A style a plugin lays over words a message already says.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkStyle {
    Bold,
    Italic,
    Strike,
    /// A tinted background behind the words, as a search's match shows.
    Highlight,
    /// Covered as a spoiler is until the person clicks it.
    Spoiler,
    /// A link to the mark's `url`, which asks before it leaves as a masked
    /// link does, since the words aren't the address.
    Link,
    /// Each letter bobs, a little after the one before it.
    Wiggle,
    /// The letters cycle through the colours of the rainbow.
    Rainbow,
    /// Only what `colour` and `background` say: the words in a colour, or on
    /// one.
    #[serde(alias = "color")]
    Colour,
}

impl MarkStyle {
    /// Whether the words move: drawn a frame at a time while on screen and
    /// still when pictures don't play.
    pub fn moves(self) -> bool {
        matches!(self, MarkStyle::Wiggle | MarkStyle::Rainbow)
    }
}

/// One style over every place the message's text says `text`.
///
/// A mark names words rather than offsets, so it means the same thing however
/// the message's markdown lays out, and it can't say anything the message
/// doesn't: words the text doesn't hold are simply not styled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub text: String,
    pub style: MarkStyle,
    /// Where a `link` mark goes: an `http` or `https` address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A line shown while the pointer is over the words, any style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tooltip: Option<String>,
    /// The words' colour and a ground behind them, `#rrggbb`, with any style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

impl Mark {
    /// The most marks one plugin lays over one message.
    pub const MAX_MARKS: usize = 16;

    /// The longest run of words one mark names, in characters.
    pub const MAX_CHARS: usize = 200;

    /// A plugin's marks, checked: a list of at most [`Self::MAX_MARKS`], each
    /// naming 1 to [`Self::MAX_CHARS`] characters of one line.
    pub fn check_all(value: &serde_json::Value) -> Result<Vec<Self>, String> {
        let marks: Vec<Mark> =
            serde_json::from_value(value.clone()).map_err(|error| format!("its marks: {error}"))?;
        if marks.len() > Self::MAX_MARKS {
            return Err(format!(
                "it laid {} marks, and a message takes at most {}",
                marks.len(),
                Self::MAX_MARKS
            ));
        }
        for mark in &marks {
            let count = mark.text.chars().count();
            if count == 0 || count > Self::MAX_CHARS {
                return Err(format!(
                    "a mark names 1 to {} characters, and one named {count}",
                    Self::MAX_CHARS
                ));
            }
            crate::text::check(&mark.text).map_err(|why| format!("a mark: {why}"))?;
            match (&mark.url, mark.style) {
                (Some(url), MarkStyle::Link) if web_address(url) => {}
                (_, MarkStyle::Link) => {
                    return Err("a link mark's url is an http or https address".to_owned());
                }
                (Some(_), _) => return Err("only a link mark has a url".to_owned()),
                (None, _) => {}
            }
            if let Some(tooltip) = &mark.tooltip {
                check_tip(tooltip).map_err(|why| format!("a mark's tooltip: {why}"))?;
            }
            crate::text::check_colour("a mark's colour", mark.colour.as_deref())?;
            crate::text::check_colour("a mark's background", mark.background.as_deref())?;
            if mark.style == MarkStyle::Colour && mark.colour.is_none() && mark.background.is_none()
            {
                return Err("a colour mark names a colour or a background".to_owned());
            }
        }
        Ok(marks)
    }
}
