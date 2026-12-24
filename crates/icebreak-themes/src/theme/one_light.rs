use super::*;

/// One Light on Icebreak's surfaces.
pub(super) const ONE_LIGHT: Theme = Theme {
    dark: false,
    rail: rgb(0xe5e5e6),
    sidebar: rgb(0xefefef),
    panel: rgb(0xe5e5e6),
    chat: rgb(0xfafafa),
    stage: rgb(0xfafafa),
    raised: rgb(0xf3f3f4),
    field: rgb(0xefefef),
    sunken: rgb(0xe5e5e6),
    hover: rgb(0xd6d7dd),
    active: rgb(0xe3e3e5),
    row_hover: rgb(0xf5f5f5),
    line: rgb(0xc6c8cf),
    edge: rgb(0xd3d3d6),
    outline: rgb(0xc6c8cf),
    outline_chat: rgb(0xc6c8cf),
    outline_field: rgb(0xc6c8cf),
    text: rgb(0x383a42),
    secondary: rgb(0x565961),
    muted: rgb(0x5d6069),
    faint: rgb(0x777983),
    accent: rgb(0x315bca),
    accent_hover: rgb(0x284eae),
    on_accent: rgb(0xffffff),
    accent_soft: rgba(0x315bca2e),
    danger: rgb(0xb52245),
    danger_hover: rgb(0x991c3a),
    on_danger: rgb(0xffffff),
    live: rgb(0x397839),
    loud: rgb(0x986801),
    link: rgb(0x245ab5),
    button_default: rgb(0xc9cbd2),
    button_default_hover: rgb(0xb8bbc5),
    overlay: rgb(0x000000),
    shimmer: rgba(0xffffff80),
    reply_spine: rgb(0xd3d3d6),
    tooltip: rgb(0xfafafa),
    avatar: rgb(0x777983),
};

/// Discord's light appearance on Icebreak's surfaces.
pub(super) const LAVENDER: Theme = Theme {
    dark: false,
    rail: rgb(0xe3e5e8),
    sidebar: rgb(0xf2f3f5),
    panel: rgb(0xe3e5e8),
    chat: rgb(0xffffff),
    stage: rgb(0xffffff),
    raised: rgb(0xf5f6f7),
    field: rgb(0xf2f3f5),
    sunken: rgb(0xe3e5e8),
    hover: rgb(0xd3d7df),
    active: rgb(0xe3e5e8),
    row_hover: rgb(0xf9f9fa),
    line: rgb(0xc4c8d2),
    edge: rgb(0xd4d7dc),
    outline: rgb(0xc4c8d2),
    outline_chat: rgb(0xc4c8d2),
    outline_field: rgb(0xc4c8d2),
    text: rgb(0x313338),
    secondary: rgb(0x45474d),
    muted: rgb(0x565b66),
    faint: rgb(0x747984),
    accent: rgb(0x4752c4),
    accent_hover: rgb(0x3c45a5),
    on_accent: rgb(0xffffff),
    accent_soft: rgba(0x4752c42e),
    danger: rgb(0xc62c31),
    danger_hover: rgb(0xa82228),
    on_danger: rgb(0xffffff),
    live: rgb(0x187d46),
    loud: rgb(0x986100),
    link: rgb(0x0069b5),
    button_default: rgb(0xc6cad5),
    button_default_hover: rgb(0xb6bdcd),
    overlay: rgb(0x000000),
    shimmer: rgba(0xffffff80),
    reply_spine: rgb(0xd4d7dc),
    tooltip: rgb(0xffffff),
    avatar: rgb(0x747984),
};

/// Gruvbox's light palette at medium contrast, with an orange accent.
pub(super) const GRUVBOX_LIGHT: Theme = Theme {
    dark: false,
    rail: rgb(0xebdbb2),
    sidebar: rgb(0xf2e5bc),
    panel: rgb(0xebdbb2),
    chat: rgb(0xfbf1c7),
    stage: rgb(0xfbf1c7),
    raised: rgb(0xf9f5d7),
    field: rgb(0xf2e5bc),
    sunken: rgb(0xebdbb2),
    hover: rgb(0xe2d2a7),
    active: rgb(0xd5c4a1),
    row_hover: rgb(0xf6ebc0),
    line: rgb(0xc4b18e),
    edge: rgb(0xa89984),
    outline: rgb(0xc4b18e),
    outline_chat: rgb(0xc4b18e),
    outline_field: rgb(0xc4b18e),
    text: rgb(0x3c3836),
    secondary: rgb(0x504945),
    muted: rgb(0x665c54),
    faint: rgb(0x7c6f64),
    accent: rgb(0xaf3a03),
    accent_hover: rgb(0x963504),
    on_accent: rgb(0xfbf1c7),
    accent_soft: rgba(0xaf3a032e),
    danger: rgb(0x9d0006),
    danger_hover: rgb(0x850006),
    on_danger: rgb(0xfbf1c7),
    live: rgb(0x79740e),
    loud: rgb(0x8f3f09),
    link: rgb(0x076678),
    button_default: rgb(0xd5c4a1),
    button_default_hover: rgb(0xcab893),
    overlay: rgb(0x000000),
    shimmer: rgba(0xffffff80),
    reply_spine: rgb(0xa89984),
    tooltip: rgb(0xf9f5d7),
    avatar: rgb(0x7c6f64),
};

/// Tokyo Night Light on Icebreak's surfaces, with a blue accent.
pub(super) const TOKYO_DAY: Theme = Theme {
    dark: false,
    rail: rgb(0xd5d8e2),
    sidebar: rgb(0xdfe1e9),
    panel: rgb(0xd5d8e2),
    chat: rgb(0xe6e7ed),
    stage: rgb(0xe6e7ed),
    raised: rgb(0xeff0f5),
    field: rgb(0xdfe1e9),
    sunken: rgb(0xd5d8e2),
    hover: rgb(0xcbcfdd),
    active: rgb(0xbfc5d6),
    row_hover: rgb(0xe3e5ec),
    line: rgb(0xb5bdcf),
    edge: rgb(0xa1abc2),
    outline: rgb(0xb5bdcf),
    outline_chat: rgb(0xb5bdcf),
    outline_field: rgb(0xb5bdcf),
    text: rgb(0x343b58),
    secondary: rgb(0x40475e),
    muted: rgb(0x525a73),
    faint: rgb(0x666e86),
    accent: rgb(0x2959aa),
    accent_hover: rgb(0x234b92),
    on_accent: rgb(0xffffff),
    accent_soft: rgba(0x2959aa2e),
    danger: rgb(0x8c4351),
    danger_hover: rgb(0x763844),
    on_danger: rgb(0xffffff),
    live: rgb(0x385f0d),
    loud: rgb(0x965027),
    link: rgb(0x0f4b6e),
    button_default: rgb(0xbfc5d6),
    button_default_hover: rgb(0xb1b9cc),
    overlay: rgb(0x000000),
    shimmer: rgba(0xffffff80),
    reply_spine: rgb(0xa1abc2),
    tooltip: rgb(0xeff0f5),
    avatar: rgb(0x666e86),
};

impl Theme {
    /// Whether it's Bonfire, or a theme of the person's own made from it:
    /// dark, with Bonfire's link colour. Bonfire draws a few things in
    /// Discord's measured inks rather than its palette's.
    pub fn bonfire(&self) -> bool {
        self.dark && self.link.rgb_part() == BONFIRE.link.rgb_part()
    }

    /// The colour of a mention without one of its own: the link colour,
    /// but Bonfire draws a mention's text as Discord's dark theme does, a
    /// light blurple.
    pub fn mention(&self) -> Colour {
        if self.bonfire() {
            rgb(0xc9cdfb)
        } else {
            self.link
        }
    }
}

/// A theme Icebreak comes with: the id a layout stores and the name Appearance
/// shows.
pub struct BuiltIn {
    pub id: &'static str,
    pub name: &'static str,
    pub family: &'static str,
    pub theme: Theme,
}

pub const YAP_BUILT_IN: BuiltIn = BuiltIn {
    id: "yap",
    name: "Yap",
    family: "Icebreak",
    theme: YAP,
};

/// The built-in themes, ordered by family and then by display name, with Yap first.
/// See docs/themes.md for palette credits.
pub const BUILT_IN: [BuiltIn; 22] = [
    YAP_BUILT_IN,
    BuiltIn {
        id: "bonfire",
        name: "Bonfire",
        family: "Icebreak",
        theme: BONFIRE,
    },
    BuiltIn {
        id: "midnight",
        name: "Midnight",
        family: "Icebreak",
        theme: MIDNIGHT,
    },
    BuiltIn {
        id: "graphite",
        name: "Graphite",
        family: "Icebreak",
        theme: GRAPHITE,
    },
    BuiltIn {
        id: "lavender",
        name: "Lavender",
        family: "Icebreak",
        theme: LAVENDER,
    },
    BuiltIn {
        id: "sakura",
        name: "Sakura",
        family: "Icebreak",
        theme: SAKURA,
    },
    BuiltIn {
        id: "void",
        name: "Void",
        family: "Icebreak",
        theme: VOID,
    },
    BuiltIn {
        id: "catppuccin-frappe",
        name: "Catppuccin Frappé",
        family: "Catppuccin",
        theme: CATPPUCCIN_FRAPPE,
    },
    BuiltIn {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        family: "Catppuccin",
        theme: CATPPUCCIN_LATTE,
    },
    BuiltIn {
        id: "catppuccin-macchiato",
        name: "Catppuccin Macchiato",
        family: "Catppuccin",
        theme: CATPPUCCIN_MACCHIATO,
    },
    BuiltIn {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        family: "Catppuccin",
        theme: CATPPUCCIN_MOCHA,
    },
    BuiltIn {
        id: "dracula",
        name: "Dracula",
        family: "Classic palettes",
        theme: DRACULA,
    },
    BuiltIn {
        id: "gruvbox-dark",
        name: "Gruvbox Dark",
        family: "Classic palettes",
        theme: GRUVBOX_DARK,
    },
    BuiltIn {
        id: "gruvbox-light",
        name: "Gruvbox Light",
        family: "Classic palettes",
        theme: GRUVBOX_LIGHT,
    },
    BuiltIn {
        id: "nord",
        name: "Nord",
        family: "Classic palettes",
        theme: NORD,
    },
    BuiltIn {
        id: "one-dark",
        name: "One Dark",
        family: "Classic palettes",
        theme: ONE_DARK,
    },
    BuiltIn {
        id: "one-light",
        name: "One Light",
        family: "Classic palettes",
        theme: ONE_LIGHT,
    },
    BuiltIn {
        id: "rose-pine-dawn",
        name: "Rosé Pine Dawn",
        family: "Classic palettes",
        theme: ROSE_PINE_DAWN,
    },
    BuiltIn {
        id: "solarized-dark",
        name: "Solarized Dark",
        family: "Classic palettes",
        theme: SOLARIZED_DARK,
    },
    BuiltIn {
        id: "solarized-light",
        name: "Solarized Light",
        family: "Classic palettes",
        theme: SOLARIZED_LIGHT,
    },
    BuiltIn {
        id: "tokyo-day",
        name: "Tokyo Day",
        family: "Classic palettes",
        theme: TOKYO_DAY,
    },
    BuiltIn {
        id: "tokyo-night",
        name: "Tokyo Night",
        family: "Classic palettes",
        theme: TOKYO_NIGHT,
    },
];

pub fn find(id: &str) -> Option<&'static BuiltIn> {
    BUILT_IN.iter().find(|theme| theme.id == id)
}

/// A theme Appearance offers, built in or the person's own, its id, and
/// the parts it colours on its own (none for a built-in one).
pub fn lookup<'a>(id: &str, custom: &'a [Custom]) -> Option<(&'a str, Theme, Parts)> {
    find(id)
        .map(|built_in| (built_in.id, built_in.theme, Parts::default()))
        .or_else(|| {
            custom
                .iter()
                .find(|custom| custom.id == id)
                .map(|custom| (custom.id.as_str(), custom.theme, custom.parts))
        })
}

/// The theme a layout chose, its id and its own parts: Yap when it chose
/// none, or one this version doesn't have or the person deleted.
pub fn chosen<'a>(id: Option<&str>, custom: &'a [Custom]) -> (&'a str, Theme, Parts) {
    id.and_then(|id| lookup(id, custom))
        .unwrap_or((YAP_BUILT_IN.id, YAP, Parts::default()))
}

/// A colour's name as `layout.toml` has it.
pub fn token(name: &str) -> String {
    if !name.as_bytes().contains(&b'_') {
        return name.to_owned();
    }
    let mut out = String::with_capacity(name.len());
    for (i, part) in name.split('_').enumerate() {
        if i > 0 {
            out.push('-');
        }
        out.push_str(part);
    }
    out
}

/// Where a colour named as `layout.toml` has it is in [`Theme::colour`].
pub fn token_index(token: &str) -> Option<usize> {
    Theme::TOKENS.iter().position(|known| *known == token)
}

impl Theme {
    /// A colour by its name as `layout.toml` has it, such as `row-hover`.
    pub fn by_token(&self, token: &str) -> Option<Colour> {
        self.colour(token_index(token)?)
    }
}

/// A colour written `#rgb`, `#rrggbb` or `#rrggbbaa`.
pub fn parse(text: &str) -> Option<Colour> {
    let digits = text.trim().strip_prefix('#')?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        3 => {
            let nibble = |shift: u32| ((value >> shift) & 0xf) * 0x11;
            Some(rgb((nibble(8) << 16) | (nibble(4) << 8) | nibble(0)))
        }
        6 => Some(rgb(value)),
        8 => Some(rgba(value)),
        _ => None,
    }
}

/// A colour as `#rrggbb`, or `#rrggbbaa` when it isn't opaque.
pub fn hex(colour: Colour) -> String {
    let rgb = colour.rgb_part();
    match colour.alpha() {
        0xff => format!("#{rgb:06x}"),
        alpha => format!("#{rgb:06x}{alpha:02x}"),
    }
}

/// Parts of the window a custom theme can colour apart from the rest, by the
/// names a theme package gives the same parts: `pill`, the pills beside the
/// rail's tiles (a package's colour of that name), and `header`, the ground of
/// the conversation's header row (a package's `header` surface). Each follows
/// one of the theme's colours until it's set, as a package's extra colours
/// follow theirs: the pill the text, the header the chat. Unset, the window
/// draws them as it does for a built-in theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub pill: Option<Colour>,
    pub header: Option<Colour>,
}

impl Parts {
    /// Each part's name as `layout.toml` writes it, in the order of
    /// [`Self::own`].
    pub const TOKENS: [&str; 2] = ["pill", "header"];

    /// The colour of the theme each part follows until it's set, in the
    /// order of [`Self::TOKENS`].
    pub const FOLLOWS: [&str; 2] = ["text", "chat"];

    /// Part `index`'s own colour, if the theme sets one.
    pub fn own(&self, index: usize) -> Option<Option<Colour>> {
        [self.pill, self.header].get(index).copied()
    }

    pub fn own_mut(&mut self, index: usize) -> Option<&mut Option<Colour>> {
        [&mut self.pill, &mut self.header].into_iter().nth(index)
    }

    /// The colour part `index` shows on `theme`: its own, else the colour
    /// it follows.
    pub fn shown(&self, index: usize, theme: &Theme) -> Option<Colour> {
        self.own(index)?
            .or_else(|| theme.by_token(Self::FOLLOWS[index]))
    }
}

/// One of the person's own themes, as a layout keeps it.
#[derive(Clone, Debug, PartialEq)]
pub struct Custom {
    /// `custom:` and a number: no built-in id has a colon. See [`tidy`].
    pub id: String,
    pub name: String,
    /// The built-in theme it began as a copy of, whose colours stand in for
    /// any it doesn't name, such as one added since it was saved.
    pub base: &'static str,
    pub theme: Theme,
    /// The parts it colours on its own; the rest follow its colours.
    pub parts: Parts,
    /// What the Slint theme creator was told. Keeping it here is required
    /// even before iced exposes every creator control: rewriting
    /// `custom_themes` must never discard an existing creator draft.
    pub creator: Option<crate::themes::creator::Spec>,
    /// The theme's package folder beyond its colours, relative to the data
    /// folder or absolute. Iced preserves the link even where it does not
    /// yet edit the package layers in that folder.
    pub folder: Option<String>,
}
