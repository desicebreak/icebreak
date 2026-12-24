use super::*;

/// The details a cell's `private` may name, as streamer mode's settings
/// and `privacy.state` name them; `true` is `plugins`.
pub const PRIVATE_SURFACES: [&str; 12] = [
    "usernames",
    "display_names",
    "avatars",
    "messages",
    "profiles",
    "statuses",
    "account",
    "invites",
    "servers",
    "dm_previews",
    "notifications",
    "plugins",
];

/// A cell's `private`: `true` is `plugins`, `false` none, a name one of
/// [`PRIVATE_SURFACES`]; any other name is `plugins` too, so a name from a
/// later version still covers.
pub(super) fn private_cover<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Private {
        Flag(bool),
        Name(String),
    }
    Ok(match Option::<Private>::deserialize(deserializer)? {
        None | Some(Private::Flag(false)) => None,
        Some(Private::Flag(true)) => Some("plugins".to_owned()),
        Some(Private::Name(name)) => Some(
            PRIVATE_SURFACES
                .iter()
                .find(|surface| **surface == name.trim())
                .map_or("plugins", |surface| surface)
                .to_owned(),
        ),
    })
}

/// The largest an image's or a tile's picture is drawn, either way.
pub const PICTURE_SIDE: f32 = 512.0;

impl Cell {
    /// The pictures this cell shows: an image's, an icon's or a tile's own
    /// and the one it shows while pointed at, or a drop-down's options'.
    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        let own = matches!(
            self.kind,
            Kind::Image | Kind::Icon | Kind::Tile | Kind::Item | Kind::Button
        );
        let options = self.kind == Kind::Dropdown;
        [self.src.as_str(), self.hover_src.as_str()]
            .into_iter()
            .filter(move |_| own)
            .chain(
                self.icons
                    .iter()
                    .map(String::as_str)
                    .filter(move |_| options),
            )
            .filter(|src| !src.is_empty())
            .chain(self.emoji_pictures.iter().map(String::as_str))
    }

    /// A picture that is a button: an image or a tile with an id.
    pub fn pressable(&self) -> bool {
        matches!(self.kind, Kind::Image | Kind::Tile | Kind::Item) && !self.id.is_empty()
    }
}

/// One tab of a `tabs` cell: its label and what it shows.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pane {
    pub label: String,
    #[serde(default)]
    pub rows: Vec<Row>,
}

/// Where an image comes from, once checked: a file of the plugin's own
/// package, or an address on a host its manifest may reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source<'a> {
    /// `asset:icons/logo.png`: a path inside the plugin's folder.
    Asset(&'a str),
    /// `https://…`, and its host.
    Web { url: &'a str, host: &'a str },
}

/// The picture kinds a plugin's image may be.
pub(super) const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "gif", "webp"];

impl Source<'_> {
    /// A picture on Discord's own CDN (`cdn.discordapp.com`,
    /// `media.discordapp.net`): an avatar, an icon, an emoji. The window shows
    /// it through Icebreak's own picture store, as it shows avatars, so it
    /// needs no `images.web` and no host in the manifest.
    pub fn discord_cdn(&self) -> bool {
        matches!(self, Source::Web { host, .. }
            if DISCORD_CDN.iter().any(|cdn| host.eq_ignore_ascii_case(cdn)))
    }
}

/// The hosts [`Source::discord_cdn`] names.
pub const DISCORD_CDN: [&str; 2] = ["cdn.discordapp.com", "media.discordapp.net"];

/// What an image's `src` names, or `None` for anything else: a path that
/// climbs out of the package, an absolute one, another scheme, another kind
/// of file.
pub fn source(src: &str) -> Option<Source<'_>> {
    if let Some(path) = src.strip_prefix("asset:") {
        let fine = !path.is_empty()
            && path.len() <= 256
            && !path.starts_with('/')
            && !path.contains('\\')
            && path
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..")
            && path.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/')
            })
            && path
                .rsplit_once('.')
                .is_some_and(|(_, kind)| PICTURES.contains(&kind.to_ascii_lowercase().as_str()));
        return fine.then_some(Source::Asset(path));
    }
    let rest = src.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    let fine = !host.is_empty()
        && src.len() <= 2048
        && !host.contains('@')
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b':'));
    fine.then_some(Source::Web { url: src, host })
}

pub(super) fn enabled() -> bool {
    true
}

pub(super) fn one() -> f32 {
    1.0
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            kind: Kind::Text,
            id: String::new(),
            text: String::new(),
            description: String::new(),
            tone: Tone::Normal,
            colour: String::new(),
            value: String::new(),
            checked: false,
            enabled: true,
            src: String::new(),
            options: Vec::new(),
            icons: Vec::new(),
            min: 0.0,
            max: 1.0,
            step: 0.0,
            tooltip: String::new(),
            icon: String::new(),
            variant: Variant::Secondary,
            small: false,
            fill: false,
            end: false,
            rows: Vec::new(),
            cells: Vec::new(),
            columns: 0,
            tabs: Vec::new(),
            items: Vec::new(),
            ordered: false,
            header: Vec::new(),
            table: Vec::new(),
            collapsed: false,
            crop: None,
            pixelated: false,
            width: None,
            height: None,
            selected: false,
            round: false,
            hover_src: String::new(),
            hover_crop: None,
            emoji_pictures: Vec::new(),
            private: None,
        }
    }
}

/// Cuts text to at most `bytes`, at a character's end.
pub(super) fn cut(text: &mut String, bytes: usize) {
    if text.len() > bytes {
        let end = (0..=bytes)
            .rev()
            .find(|&end| text.is_char_boundary(end))
            .unwrap_or(0);
        text.truncate(end);
    }
}

impl Tree {
    /// A tree from a plugin's JSON, checked and capped for a small surface
    /// ([`Limits::SMALL`]); see [`Tree::checked_within`].
    pub fn parse(text: &str) -> Result<Self, String> {
        Self::parse_within(text, Limits::SMALL)
    }

    /// A tree from a plugin's JSON, checked against `limits`.
    pub fn parse_within(text: &str, limits: Limits) -> Result<Self, String> {
        let tree: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        tree.checked_within(limits)
    }

    /// A tree from an already-decoded JSON value, checked and capped for a
    /// small surface ([`Limits::SMALL`]); see [`Tree::checked_within`].
    pub fn parse_value(value: serde_json::Value) -> Result<Self, String> {
        Self::parse_value_within(value, Limits::SMALL)
    }

    /// A tree from an already-decoded JSON value, checked against `limits`.
    pub fn parse_value_within(value: serde_json::Value, limits: Limits) -> Result<Self, String> {
        let tree: Self = serde_json::from_value(value).map_err(|error| error.to_string())?;
        tree.checked_within(limits)
    }

    pub fn checked(self) -> Result<Self, String> {
        self.checked_within(Limits::SMALL)
    }

    /// The tree as it may be drawn: refused when it has more rows and cells
    /// than `limits.nodes` (a list's item and a table's cell count as one
    /// each), nests deeper than `limits.depth`, or has an interactive or
    /// stateful cell without a plain id; text over [`NODE_TEXT`] bytes is
    /// cut, and characters that hide or turn text around are taken out.
    pub fn checked_within(mut self, limits: Limits) -> Result<Self, String> {
        let nodes = count(&self.rows);
        if nodes > limits.nodes {
            return Err(format!(
                "it has {nodes} rows and cells, over {}",
                limits.nodes
            ));
        }
        check_rows(&mut self.rows, 1, limits.depth)?;
        Ok(self)
    }

    /// Every cell of the tree, those inside containers too.
    pub fn cells(&self) -> Vec<&Cell> {
        fn walk<'a>(rows: &'a [Row], into: &mut Vec<&'a Cell>) {
            for row in rows {
                for cell in &row.cells {
                    walk_cell(cell, into);
                }
            }
        }
        fn walk_cell<'a>(cell: &'a Cell, into: &mut Vec<&'a Cell>) {
            into.push(cell);
            walk(&cell.rows, into);
            for inner in &cell.cells {
                walk_cell(inner, into);
            }
            for pane in &cell.tabs {
                walk(&pane.rows, into);
            }
        }
        let mut cells = Vec::new();
        walk(&self.rows, &mut cells);
        cells
    }
}

/// The rows and cells in `rows`, those of containers too.
pub(super) fn count(rows: &[Row]) -> usize {
    rows.iter()
        .map(|row| 1 + row.cells.iter().map(count_cell).sum::<usize>())
        .sum()
}

pub(super) fn count_cell(cell: &Cell) -> usize {
    1 + count(&cell.rows)
        + cell.cells.iter().map(count_cell).sum::<usize>()
        + cell
            .tabs
            .iter()
            .map(|pane| 1 + count(&pane.rows))
            .sum::<usize>()
        + cell.items.len()
        + cell.header.len()
        + cell.table.iter().map(Vec::len).sum::<usize>()
}

pub(super) fn check_rows(rows: &mut [Row], depth: usize, most: usize) -> Result<(), String> {
    if depth > most {
        return Err(format!("its containers nest deeper than {most} levels"));
    }
    for row in rows {
        row.indent = row.indent.min(3);
        if icebreak_plugin_api::text::colour(&row.colour).is_none() {
            row.colour.clear();
        }
        for cell in &mut row.cells {
            check_cell(cell, depth, most)?;
        }
    }
    Ok(())
}

/// Plain words on one line, cut to `chars`: an option, a label, a tooltip.
pub(super) fn line(text: &str, chars: usize) -> String {
    let mut kept: String = icebreak_plugin_api::text::strip(text)
        .chars()
        .take(chars)
        .collect();
    kept.retain(|character| !character.is_control());
    kept
}

/// Markdown a plugin wrote, its hiding characters taken out and cut.
pub(super) fn words(text: &str) -> String {
    let mut kept = icebreak_plugin_api::text::strip(text);
    cut(&mut kept, NODE_TEXT);
    kept
}

/// The most custom emoji pictures one text cell fetches.
pub(super) const EMOJI_PICTURES: usize = 16;
