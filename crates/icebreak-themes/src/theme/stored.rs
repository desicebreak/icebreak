use super::*;

/// A custom theme in `layout.toml`: each colour as text, by its name as
/// [`token`] gives it.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Stored {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) base: String,
    pub(super) dark: Option<bool>,
    pub(super) colours: std::collections::BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) creator: Option<crate::themes::creator::Spec>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) folder: Option<String>,
}

/// A theme's base, colours and parts as a stored or shared file names them:
/// the base's colours with `dark` and each colour that is one laid over them.
/// A part the file doesn't name follows the theme's own colour, not the
/// base's, so a theme saved before the part existed looks as it did. Also
/// counts the colours Icebreak knows whose text isn't a colour, which keep the
/// base's.
pub(super) fn assemble(
    base: &str,
    dark: Option<bool>,
    colours: &std::collections::BTreeMap<String, String>,
) -> (&'static str, Theme, Parts, usize) {
    let base = find(base).unwrap_or(&YAP_BUILT_IN);
    let mut theme = base.theme;
    theme.dark = dark.unwrap_or(theme.dark);
    let mut parts = Parts::default();
    let mut skipped = 0;
    for (token, text) in colours {
        let part = Parts::TOKENS.iter().position(|part| part == token);
        let Some(index) = token_index(token).or(part) else {
            continue;
        };
        let Some(colour) = parse(text) else {
            skipped += 1;
            continue;
        };
        if token_index(token).is_some() {
            if let Some(slot) = theme.colour_mut(index) {
                *slot = colour;
            }
        } else if let Some(slot) = parts.own_mut(index) {
            *slot = Some(colour);
        }
    }
    (base.id, theme, parts, skipped)
}

/// Every colour of a theme as text, by its name as [`token`] gives it, and
/// each part it colours on its own by its name in [`Parts::TOKENS`].
pub(super) fn written(theme: &Theme, parts: &Parts) -> std::collections::BTreeMap<String, String> {
    let colours = Theme::NAMES
        .iter()
        .enumerate()
        .filter_map(|(index, name)| Some((token(name), hex(theme.colour(index)?))));
    let own = Parts::TOKENS
        .iter()
        .enumerate()
        .filter_map(|(index, part)| Some(((*part).to_owned(), hex(parts.own(index)??))));
    colours.chain(own).collect()
}

impl From<Stored> for Custom {
    fn from(stored: Stored) -> Self {
        let (base, theme, parts, _) = assemble(&stored.base, stored.dark, &stored.colours);
        Self {
            id: stored.id,
            name: stored.name,
            base,
            theme,
            parts,
            creator: stored.creator,
            folder: stored.folder.filter(|folder| !folder.trim().is_empty()),
        }
    }
}

impl From<&Custom> for Stored {
    fn from(custom: &Custom) -> Self {
        Self {
            id: custom.id.clone(),
            name: custom.name.clone(),
            base: custom.base.to_owned(),
            dark: Some(custom.theme.dark),
            colours: written(&custom.theme, &custom.parts),
            creator: custom.creator.clone(),
            folder: custom.folder.clone(),
        }
    }
}

impl serde::Serialize for Custom {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Stored::from(self).serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for Custom {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Stored::deserialize(deserializer).map(Self::from)
    }
}

/// What a theme file says in its `format`, so that a file of anything else
/// is turned away.
pub(super) const FILE_FORMAT: &str = "icebreak-theme";

/// The version of the file, which grows only for a change an older Icebreak
/// would read wrongly; a colour added later needs none, as a missing one
/// takes the base's.
pub(super) const FILE_VERSION: u32 = 1;

/// The most a theme file may hold. One holds about 2 KiB.
pub const FILE_LIMIT: u64 = 64 * 1024;

/// The longest name a theme taken from a file keeps, in characters.
pub(super) const NAME_LIMIT: usize = 48;

/// A theme as shared in a file: the same fields as `layout.toml` keeps, but
/// no id, which is the reader's to give, and the format and version first.
#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Shared {
    pub(super) format: String,
    pub(super) version: u32,
    #[serde(default)]
    pub(super) name: String,
    #[serde(default)]
    pub(super) base: String,
    #[serde(default)]
    pub(super) dark: Option<bool>,
    #[serde(default)]
    pub(super) colours: std::collections::BTreeMap<String, String>,
}

/// A theme read from a file, ready to be kept among the person's own.
#[derive(Debug, PartialEq)]
pub struct Imported {
    pub name: String,
    pub base: &'static str,
    pub theme: Theme,
    /// The parts the file colours on its own; the rest follow its colours.
    pub parts: Parts,
    /// Colours of the file whose text wasn't a colour, which keep the base's.
    pub skipped: usize,
}

/// Why a file isn't taken as a theme, in words for the person.
#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    TooLarge,
    NotATheme,
    Newer,
    Empty,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooLarge => "That is too large to be a theme.",
            Self::NotATheme => "That is not an Icebreak theme.",
            Self::Newer => "That theme was made by a newer Icebreak. Update to use it.",
            Self::Empty => "That theme names no colours Icebreak knows.",
        })
    }
}

/// A theme as the text of a file to share, formatted as TOML so that people
/// can read and edit it.
pub fn export(name: &str, base: &str, theme: &Theme, parts: &Parts) -> String {
    let shared = Shared {
        format: FILE_FORMAT.into(),
        version: FILE_VERSION,
        name: name.into(),
        base: base.into(),
        dark: Some(theme.dark),
        colours: written(theme, parts),
    };
    let mut text = toml::to_string_pretty(&shared).expect("a theme serializes");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

/// Reads a theme file. A name or colour it doesn't know is left out, and a
/// colour it lacks takes the base's, as in `layout.toml`, so that a file
/// from another version of Icebreak loads.
pub fn import(bytes: &[u8]) -> Result<Imported, ImportError> {
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(ImportError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| ImportError::NotATheme)?;
    let shared: Shared = toml::from_str(text).map_err(|_| ImportError::NotATheme)?;
    if shared.format != FILE_FORMAT {
        return Err(ImportError::NotATheme);
    }
    if shared.version > FILE_VERSION {
        return Err(ImportError::Newer);
    }
    if !shared
        .colours
        .keys()
        .any(|token| token_index(token).is_some())
    {
        return Err(ImportError::Empty);
    }
    let (base, theme, parts, skipped) = assemble(&shared.base, shared.dark, &shared.colours);
    Ok(Imported {
        name: clean_name(&shared.name),
        base,
        theme,
        parts,
        skipped,
    })
}

/// A name from a file, without control characters or more than a card can
/// show; "Imported theme" when nothing is left.
pub(super) fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_LIMIT)
        .collect();
    match name.trim() {
        "" => "Imported theme".into(),
        name => name.into(),
    }
}

/// A name for a theme file to save as: the theme's name with what a file name
/// shouldn't hold swapped for `-`, then `.icebreak-theme.toml`.
pub fn file_name(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    match stem.trim().trim_matches('-') {
        "" => "theme.icebreak-theme.toml".into(),
        stem => format!("{stem}.icebreak-theme.toml"),
    }
}

/// The number in a custom theme's id, if it's one Icebreak gives.
pub(super) fn custom_number(id: &str) -> Option<u32> {
    id.strip_prefix("custom:")?.parse().ok()
}

/// An id for a new custom theme, after those there are.
pub fn new_id(custom: &[Custom]) -> String {
    let last = custom
        .iter()
        .filter_map(|custom| custom_number(&custom.id))
        .max()
        .unwrap_or(0);
    format!("custom:{}", last + 1)
}

/// Gives a new id to each custom theme from `layout.toml` whose id Icebreak
/// wouldn't have given, or that another has, so that ids stay apart from
/// the built-in ones and from each other.
pub fn tidy(custom: &mut [Custom]) {
    let mut seen = std::collections::HashSet::new();
    let unfit: Vec<usize> = (0..custom.len())
        .filter(|&index| {
            custom_number(&custom[index].id).is_none() || !seen.insert(custom[index].id.clone())
        })
        .collect();
    for index in unfit {
        custom[index].id = new_id(custom);
    }
}

/// A theme a new one can start as.
pub struct Start<'a> {
    pub id: &'a str,
    /// The built-in theme it is or began as.
    pub base: &'static str,
    pub name: &'a str,
    pub theme: Theme,
    pub parts: Parts,
}

/// What a new theme can start as: every theme Appearance offers, in its
/// order.
pub fn starts(custom: &[Custom]) -> impl Iterator<Item = Start<'_>> {
    BUILT_IN
        .iter()
        .map(|built_in| Start {
            id: built_in.id,
            base: built_in.id,
            name: built_in.name,
            theme: built_in.theme,
            parts: Parts::default(),
        })
        .chain(custom.iter().map(|custom| Start {
            id: &custom.id,
            base: custom.base,
            name: &custom.name,
            theme: custom.theme,
            parts: custom.parts,
        }))
}

/// Sets the colours plugins lay over every theme, shown the next time a
/// window draws.
#[cfg(feature = "plugins")]
pub fn set_overlay(colours: Vec<(&'static str, u32)>) {
    overlay::set(colours);
}

/// Shows the chosen theme without plugins' colours while a dialog no plugin
/// may restyle is open, such as the question before leaving for a link, and
/// with them again once it closes.
#[cfg(feature = "plugins")]
pub fn protect(open: bool) {
    overlay::protect(open);
}

/// The theme a window draws with: `theme`, with the plugins' colours over it
/// unless a dialog no plugin may restyle is open.
pub fn shown(theme: &Theme) -> Theme {
    #[cfg(feature = "plugins")]
    {
        overlay::over(theme)
    }
    #[cfg(not(feature = "plugins"))]
    {
        *theme
    }
}
