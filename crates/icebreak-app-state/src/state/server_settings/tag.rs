//! Server Tag: the tag members may wear beside their name, its badge and the
//! badge's colours (the behaviour is in the admin area; this file holds the
//! types)

use icebreak_protocol::chat::{GuildSettings, ServerSettingsChange, TagChange, TagProfile};
use icebreak_text::i18n::{later, tr};

/// A tag's length, and the boosts Discord asks for one.
pub const TAG_LIMIT: usize = 4;
pub const TAG_LEAST: usize = 2;
pub const TAG_BOOSTS: u32 = 3;

/// A badge Discord offers: its type, its name, and the pack it's in with its
/// place there, none for those every tag may have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Badge {
    pub kind: u8,
    pub name: &'static str,
    pub pack: Option<(usize, usize)>,
}

const fn badge(kind: u8, name: &'static str) -> Badge {
    Badge {
        kind,
        name,
        pack: None,
    }
}

const fn packed(kind: u8, name: &'static str, pack: usize, place: usize) -> Badge {
    Badge {
        pack: Some((pack, place)),
        ..badge(kind, name)
    }
}

/// Discord's badges, as Discord's client lists them: those every tag may
/// have, then each pack's. A `place` counts along its pack's picture, three
/// over two.
pub const BADGES: [Badge; 30] = [
    badge(6, later("Leaf")),
    badge(0, later("Sword")),
    badge(7, later("Heart")),
    badge(8, later("Fire")),
    badge(1, later("Water drop")),
    badge(2, later("Skull")),
    badge(4, later("Moon")),
    badge(5, later("Lightning")),
    badge(9, later("Compass")),
    badge(3, later("Toadstool")),
    packed(25, later("Cat"), 0, 0),
    packed(24, later("Goat"), 0, 1),
    packed(22, later("Dog"), 0, 2),
    packed(21, later("Bunny"), 0, 3),
    packed(23, later("Frog"), 0, 4),
    packed(26, later("Diamond"), 1, 0),
    packed(27, later("Crown"), 1, 1),
    packed(28, later("Trophy"), 1, 2),
    packed(29, later("Money bag"), 1, 3),
    packed(30, later("Dollar sign"), 1, 4),
    packed(35, later("Wilted flower"), 2, 0),
    packed(33, later("Potted plant"), 2, 1),
    packed(34, later("Maple"), 2, 2),
    packed(32, later("Blossom"), 2, 3),
    packed(31, later("Clover"), 2, 4),
    packed(39, later("Spider"), 3, 0),
    packed(40, later("Bee"), 3, 1),
    packed(36, later("Butterfly"), 3, 2),
    packed(38, later("Caterpillar"), 3, 3),
    packed(37, later("Snail"), 3, 4),
];

/// The badge packs: each one's name, the feature that
/// gives it, and the boosts Discord asks for it.
pub const PACKS: [(&str, &str, u32); 4] = [
    (later("Pets"), "GUILD_TAGS_BADGE_PACK_PETS", 3),
    (later("Flex"), "GUILD_TAGS_BADGE_PACK_FLEX", 5),
    (later("Plant"), "GUILD_TAGS_BADGE_PACK_PLANT", 3),
    (
        later("Creepy crawlies"),
        "GUILD_TAGS_BADGE_PACK_CREEPY_CRAWLIES",
        2,
    ),
];

/// Discord's colours to choose from, as its client has them: each a badge's
/// primary and its lighter secondary.
pub const TAG_COLORS: [(u32, u32); 13] = [
    (0xff1c90, 0xff7fc0),
    (0xff8f1c, 0xffae77),
    (0xeebe1a, 0xfffc7f),
    (0x32a070, 0x57b59e),
    (0x32839a, 0x71c2d9),
    (0x8a43ff, 0xbd95ff),
    (0x9b3fe5, 0xcc8dff),
    (0x942e8f, 0xd46cb5),
    (0xd14242, 0xff8989),
    (0x814300, 0xa88a6c),
    (0x717224, 0xc3c3c3),
    (0x5d1d47, 0xc58fbb),
    (0x222222, 0xcccccc),
];

/// Something done on Server Tag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagInput {
    Name(String),
    Badge(u8),
    Colors(u32, u32),
    /// A custom colour, as typed.
    Primary(String),
    Secondary(String),
}

/// `#rrggbb`, with or without its `#`.
fn parse_hex(text: &str) -> Option<u32> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    (digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(digits, 16).ok())?
}

pub fn hex(color: u32) -> String {
    format!("#{color:06x}")
}

/// Server Tag, with its draft.
#[derive(Clone, Debug)]
pub struct TagPage {
    /// What Discord has.
    pub original: TagProfile,
    pub settings: GuildSettings,
    pub tag: String,
    pub badge: u8,
    /// The colours as their fields have them.
    pub primary: String,
    pub secondary: String,
}

impl TagPage {
    pub fn new(original: TagProfile, settings: GuildSettings) -> Self {
        Self {
            tag: original.tag.clone(),
            badge: original.badge,
            primary: hex(original.primary),
            secondary: hex(original.secondary),
            original,
            settings,
        }
    }

    /// Whether the server's boosts give it a tag.
    pub fn unlocked(&self) -> bool {
        self.settings.has("GUILD_TAGS")
    }

    /// Whether the server may have a badge: its tag's own it keeps.
    pub fn offers(&self, badge: &Badge) -> bool {
        self.unlocked()
            && badge
                .pack
                .is_none_or(|(pack, _)| self.settings.has(PACKS[pack].1))
    }

    /// The badge's colours, once both are ones.
    pub fn colors(&self) -> Option<(u32, u32)> {
        Some((parse_hex(&self.primary)?, parse_hex(&self.secondary)?))
    }

    /// The picture Discord has of the badge, while the draft keeps it.
    pub fn picture(&self) -> Option<&str> {
        let original = &self.original;
        self.original.picture.as_deref().filter(|_| {
            self.badge == original.badge
                && self.colors() == Some((original.primary, original.secondary))
        })
    }

    pub fn input(&mut self, input: TagInput) {
        if !self.unlocked() {
            return;
        }
        match input {
            TagInput::Name(text) => {
                self.tag = text
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .take(TAG_LIMIT)
                    .collect();
            }
            TagInput::Badge(kind) => {
                if BADGES
                    .iter()
                    .any(|badge| badge.kind == kind && self.offers(badge))
                {
                    self.badge = kind;
                }
            }
            TagInput::Colors(primary, secondary) => {
                self.primary = hex(primary);
                self.secondary = hex(secondary);
            }
            TagInput::Primary(text) => self.primary = text,
            TagInput::Secondary(text) => self.secondary = text,
        }
    }

    pub fn undo(&mut self) {
        *self = Self::new(
            std::mem::take(&mut self.original),
            std::mem::take(&mut self.settings),
        );
    }

    /// Why the draft can't be saved as it is.
    pub fn problem(&self) -> Option<String> {
        let length = self.tag.chars().count();
        let words = if self.colors().is_none() {
            later("Write a color as # and six digits, such as #5865f2.")
        } else if length == 0 && self.original.tag.is_empty() && self.restyled() {
            later("Write a tag to save its badge.")
        } else if length != 0 && length < TAG_LEAST {
            later("A tag is 2 to 4 letters or numbers.")
        } else {
            return None;
        };
        Some(tr(words).to_owned())
    }

    fn restyled(&self) -> bool {
        self.badge != self.original.badge
            || self.colors() != Some((self.original.primary, self.original.secondary))
    }

    /// What saving would change; none when nothing does.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        let renamed = self.tag != self.original.tag;
        if !renamed && !self.restyled() {
            return None;
        }
        let (primary, secondary) = self
            .colors()
            .unwrap_or((self.original.primary, self.original.secondary));
        Some(ServerSettingsChange::Tag(TagChange {
            tag: renamed.then(|| (!self.tag.is_empty()).then(|| self.tag.clone())),
            badge: self.badge,
            primary,
            secondary,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(features: &[&str]) -> TagPage {
        TagPage::new(
            TagProfile {
                tag: "BUG".into(),
                badge: 6,
                primary: 0x32a070,
                secondary: 0x57b59e,
                picture: Some("badge.png".into()),
                ..TagProfile::default()
            },
            GuildSettings {
                features: features.iter().map(|&feature| feature.into()).collect(),
                ..GuildSettings::default()
            },
        )
    }

    fn change(page: &TagPage) -> TagChange {
        match page.change() {
            Some(ServerSettingsChange::Tag(change)) => change,
            _ => panic!("a change"),
        }
    }

    #[test]
    fn a_new_badge_leaves_the_tag_on_its_members() {
        let mut page = page(&["GUILD_TAGS"]);
        assert!(page.change().is_none() && page.picture().is_some());
        page.input(TagInput::Badge(0));
        assert_eq!((change(&page).tag, change(&page).badge), (None, 0));
        assert!(page.picture().is_none(), "Discord has no picture of it yet");
        page.input(TagInput::Name("B-U G!S!".into()));
        assert_eq!(change(&page).tag, Some(Some("BUGS".into())));
        page.input(TagInput::Name("B".into()));
        assert!(page.problem().is_some());
        page.input(TagInput::Name(String::new()));
        assert!(page.problem().is_none());
        assert_eq!(change(&page).tag, Some(None), "an empty one removes it");
        page.undo();
        assert!(page.change().is_none());
    }

    #[test]
    fn a_custom_color_waits_until_it_is_one() {
        let mut page = page(&["GUILD_TAGS"]);
        page.input(TagInput::Primary("#12".into()));
        assert!(page.problem().is_some() && page.change().is_some());
        page.input(TagInput::Primary("123456".into()));
        assert!(page.problem().is_none());
        assert_eq!(change(&page).primary, 0x123456);
    }

    #[test]
    fn a_server_without_the_boosts_changes_nothing() {
        let mut locked = page(&[]);
        locked.input(TagInput::Badge(0));
        locked.input(TagInput::Name("NEW".into()));
        assert!(locked.change().is_none());
        // A pack's badge takes its pack.
        let mut page = page(&["GUILD_TAGS"]);
        page.input(TagInput::Badge(25));
        assert!(page.change().is_none());
        page.settings
            .features
            .push("GUILD_TAGS_BADGE_PACK_PETS".into());
        page.input(TagInput::Badge(25));
        assert_eq!(change(&page).badge, 25);
    }
}
