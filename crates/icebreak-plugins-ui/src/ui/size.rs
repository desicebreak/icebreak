use super::*;

/// Whether `id` names a part no plugin may hide or replace, as
/// [`PROTECTED_PARTS`] lists them.
pub fn protected_part(id: &str) -> bool {
    PROTECTED_PARTS.iter().any(|name| {
        id == name.trim_end_matches('.') || (name.ends_with('.') && id.starts_with(name))
    })
}

/// The built-in menu rows a plugin can hide, relabel or move, by the id
/// `src/ui/menus.rs` gives each. A new built-in row is protected until it's
/// added here. No row drawn in the danger tone is here, nor any that shows
/// or controls a call, nor the friend and block rows.
pub const EDITABLE_ROWS: [&str; 41] = [
    "mark-read",
    "join-voice",
    "open-chat",
    "profile",
    "message",
    "pin",
    "unpin",
    "call",
    "add-note",
    "add-nickname",
    "edit-nickname",
    "close-dm",
    "invite-to-server",
    "ignore",
    "unignore",
    "mute",
    "unmute",
    "copy-link",
    "copy-id",
    "mention",
    "server-nickname",
    "roles",
    "channel-mute",
    "channel-notifications",
    "mute-server",
    "unmute-server",
    "server-notifications",
    "hide-muted",
    "show-all-channels",
    "invite",
    "pin-channel",
    "unpin-channel",
    "add-to-channel-list",
    "remove-from-channel-list",
    "unfollow-category",
    "join-thread",
    "leave-thread",
    "create-channel",
    "create-category",
    "edit-channel",
    "server-settings",
];

/// The built-in rows drawn in the danger tone, which can't be hidden,
/// relabelled or moved; `src/ui/menus.rs` checks this list against its own.
pub const DANGER_ROWS: [&str; 12] = [
    "unfriend",
    "block",
    "timeout",
    "kick",
    "ban",
    "server-mute",
    "server-deafen",
    "disconnect",
    "delete-channel",
    "leave-server",
    "leave-group",
    "transfer-ownership",
];

/// The colours a plugin can set, as `ui/theme.slint` names them;
/// `src/ui/theme.rs` checks this list against its own.
pub const COLOURS: [&str; 37] = [
    "rail",
    "sidebar",
    "panel",
    "chat",
    "stage",
    "raised",
    "field",
    "sunken",
    "hover",
    "active",
    "row-hover",
    "line",
    "edge",
    "outline",
    "outline-chat",
    "outline-field",
    "text",
    "secondary",
    "muted",
    "faint",
    "accent",
    "accent-hover",
    "on-accent",
    "accent-soft",
    "danger",
    "danger-hover",
    "on-danger",
    "live",
    "loud",
    "link",
    "button-default",
    "button-default-hover",
    "overlay",
    "shimmer",
    "reply-spine",
    "tooltip",
    "avatar",
];

/// Icebreak's warnings are drawn in these, so no plugin sets them.
pub const LOCKED_COLOURS: [&str; 3] = ["danger", "danger-hover", "on-danger"];

/// The surfaces most text is drawn on.
pub(super) const SURFACES: [&str; 5] = ["sidebar", "panel", "chat", "raised", "field"];

/// Each text colour and the surfaces it's drawn on, which it must stay
/// readable against.
pub const TEXT_ON: [(&str, &[&str]); 6] = [
    ("text", &SURFACES),
    ("secondary", &SURFACES),
    ("muted", &SURFACES),
    ("faint", &SURFACES),
    ("link", &SURFACES),
    ("on-accent", &["accent"]),
];

/// The contrast WCAG asks of body text.
pub const READABLE: f64 = 4.5;

/// A colour written `#rgb`, `#rrggbb` or `#rrggbbaa`, as ARGB.
pub fn parse_colour(text: &str) -> Option<u32> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        3 => {
            let nibble = |shift: u32| ((value >> shift) & 0xf) * 0x11;
            Some(0xff00_0000 | (nibble(8) << 16) | (nibble(4) << 8) | nibble(0))
        }
        6 => Some(0xff00_0000 | value),
        8 => Some(value.rotate_right(8)),
        _ => None,
    }
}

/// How much two colours contrast, from 1 to 21, as WCAG measures it; a
/// translucent foreground is laid over the background first.
pub fn contrast(foreground: u32, background: u32) -> f64 {
    let channel = |colour: u32, shift: u32| f64::from((colour >> shift) & 0xff) / 255.0;
    let alpha = f64::from(foreground >> 24) / 255.0;
    let luminance = |rgb: [f64; 3]| {
        let linear = |value: f64| {
            if value <= 0.039_28 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2])
    };
    let back = [16, 8, 0].map(|shift| channel(background, shift));
    let front = [16, 8, 0]
        .map(|shift| channel(foreground, shift))
        .into_iter()
        .zip(back)
        .map(|(front, back)| front * alpha + back * (1.0 - alpha))
        .collect::<Vec<_>>();
    let (one, two) = (luminance([front[0], front[1], front[2]]), luminance(back));
    (one.max(two) + 0.05) / (one.min(two) + 0.05)
}

/// The colours of an overlay that would leave text hard to read, each with
/// why: a text colour, or a surface under text, that brings a pair under
/// [`READABLE`]. A theme whose own pair is already lower than that only has
/// to keep its own contrast. `theme` gives the unmodified theme's colour by
/// name.
pub fn unreadable(
    theme: impl Fn(&str) -> Option<u32>,
    overlay: &[(&'static str, u32)],
) -> Vec<(&'static str, String)> {
    let mut refused: Vec<(&'static str, String)> = Vec::new();
    loop {
        let shown = |name: &str| {
            overlay
                .iter()
                .find(|(token, _)| *token == name && !refused.iter().any(|(gone, _)| gone == token))
                .map(|&(_, colour)| colour)
                .or_else(|| theme(name))
        };
        let changed = |name: &str| {
            overlay.iter().any(|(token, _)| *token == name)
                && !refused.iter().any(|(gone, _)| *gone == name)
        };
        let failing = TEXT_ON.iter().find_map(|&(text, surfaces)| {
            surfaces.iter().find_map(|&surface| {
                if !changed(text) && !changed(surface) {
                    return None;
                }
                let (Some(front), Some(back)) = (shown(text), shown(surface)) else {
                    return None;
                };
                let own = theme(text)
                    .zip(theme(surface))
                    .map_or(READABLE, |(front, back)| contrast(front, back));
                let needed = READABLE.min(own) - 0.005;
                let ratio = contrast(front, back);
                (ratio < needed).then(|| {
                    let token = if changed(text) { text } else { surface };
                    let why = format!(
                        "{text} on {surface} would contrast {ratio:.1}:1, under {:.1}:1",
                        needed + 0.005
                    );
                    (token, why)
                })
            })
        });
        match failing {
            Some(refusal) => refused.push(refusal),
            None => return refused,
        }
    }
}

/// A size a plugin can set, in logical pixels, each clamped to its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Size {
    TextSize,
    SidebarWidth,
    MembersWidth,
    ChannelRowHeight,
    MessageGap,
    MessageGroupGap,
}

impl Size {
    pub const ALL: [Self; 6] = [
        Self::TextSize,
        Self::SidebarWidth,
        Self::MembersWidth,
        Self::ChannelRowHeight,
        Self::MessageGap,
        Self::MessageGroupGap,
    ];

    /// Its name in a manifest, and in `ClientStyle` with `-plugin` after it.
    pub const fn id(self) -> &'static str {
        match self {
            Self::TextSize => "text-size",
            Self::SidebarWidth => "sidebar-width",
            Self::MembersWidth => "members-width",
            Self::ChannelRowHeight => "channel-row-height",
            Self::MessageGap => "message-gap",
            Self::MessageGroupGap => "message-group-gap",
        }
    }

    pub const fn range(self) -> (f32, f32) {
        match self {
            Self::TextSize => (12.0, 20.0),
            Self::SidebarWidth => (200.0, 420.0),
            Self::MembersWidth => (200.0, 360.0),
            Self::ChannelRowHeight => (24.0, 48.0),
            Self::MessageGap => (0.0, 12.0),
            Self::MessageGroupGap => (0.0, 32.0),
        }
    }

    pub(super) fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|size| size.id() == id)
    }
}

/// A manifest's `ui` section.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ui {
    #[serde(default)]
    pub menu: Vec<RowEdit>,
    #[serde(default)]
    pub parts: Parts,
    #[serde(default)]
    pub colors: BTreeMap<String, String>,
    #[serde(default)]
    pub sizes: BTreeMap<String, f64>,
}

/// A change to one built-in menu row.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowEdit {
    pub target: Target,
    pub row: String,
    #[serde(default)]
    pub hide: bool,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub before: Option<String>,
    #[serde(default)]
    pub after: Option<String>,
    #[serde(default)]
    pub when: When,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parts {
    #[serde(default)]
    pub hide: Vec<String>,
    #[serde(default)]
    pub replace: Vec<String>,
}

/// A row a plugin adds to a menu; choosing it calls the plugin's `action`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    pub target: Target,
    pub label: String,
    /// One of the kit's icons ([`ICONS`]), drawn beside its label; a
    /// picture of the plugin's own isn't drawn yet.
    #[serde(default)]
    pub icon: Option<String>,
    pub action: String,
    #[serde(default)]
    pub when: When,
}

/// A button a plugin adds where Icebreak already draws a row of its own, from
/// its manifest, so it shows without the plugin running: `rail_items` at the
/// bottom of the server rail, and `header_buttons` in a conversation's header.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Button {
    pub label: String,
    /// What choosing it tells the plugin, as `plugin/<index>/<action>`.
    pub action: String,
    /// One of [`ICONS`], which a header button is drawn with; another name
    /// is left out when the manifest is checked.
    pub icon: Option<String>,
}

/// Where a moved row goes: before or after another row of its group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Before(String),
    After(String),
}

/// A built-in row's change, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct RowChange {
    pub target: Target,
    pub row: String,
    pub hide: bool,
    pub label: Option<String>,
    pub place: Option<Place>,
    pub when: When,
}

/// One checked change to built-in UI.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Row(RowChange),
    HidePart(Part),
    ReplacePart(Part),
    /// A colour by its token, as ARGB.
    Colour(&'static str, u32),
    Size(Size, f32),
}

/// What two changes collide on.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Row(Target, String),
    Part(Part),
    Colour(&'static str),
    Size(Size),
}

impl Change {
    pub fn key(&self) -> Key {
        match self {
            Self::Row(row) => Key::Row(row.target, row.row.clone()),
            Self::HidePart(part) | Self::ReplacePart(part) => Key::Part(*part),
            Self::Colour(token, _) => Key::Colour(token),
            Self::Size(size, _) => Key::Size(*size),
        }
    }

    /// Two plugins making these changes want the same: both hide one part,
    /// or set one colour or size alike.
    pub(super) fn agrees(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::HidePart(one), Self::HidePart(two)) => one == two,
            (Self::Colour(one, a), Self::Colour(two, b)) => one == two && a == b,
            (Self::Size(one, a), Self::Size(two, b)) => one == two && a == b,
            _ => false,
        }
    }

    /// The change in words, as the review dialog lists it.
    pub fn words(&self) -> String {
        match self {
            Self::Row(row) if row.hide => format!("Hides {} in a menu", row.row),
            Self::Row(row) => match &row.label {
                Some(label) => format!("Renames {} in a menu to “{label}”", row.row),
                None => format!("Moves {} in a menu", row.row),
            },
            Self::HidePart(part) => format!("Hides: {}", part.words()),
            Self::ReplacePart(part) => format!("Replaces: {}", part.words()),
            Self::Colour(token, _) => format!("Recolours the interface ({token})"),
            Self::Size(size, value) => format!("Sets {} to {value}", size.id()),
        }
    }
}

/// A row a plugin adds, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct AddedRow {
    pub target: Target,
    pub label: String,
    pub action: String,
    pub when: When,
    /// The kit's icon it draws, when its `icon` names one of [`ICONS`].
    pub icon: Option<&'static str>,
}

/// Something in a manifest Icebreak won't apply, and why, as the plugin's
/// page says it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub what: String,
    pub why: String,
}

/// A plugin's interface changes after checking: what applies, and what
/// was refused.
#[derive(Clone, Debug, Default)]
pub struct Checked {
    pub id: String,
    pub name: String,
    pub changes: Vec<Change>,
    pub rows: Vec<AddedRow>,
    /// The buttons it adds to the server rail's bottom, checked.
    pub rail: Vec<Button>,
    /// The buttons it adds to a conversation's header, checked.
    pub header: Vec<Button>,
    pub refused: Vec<Refusal>,
}
