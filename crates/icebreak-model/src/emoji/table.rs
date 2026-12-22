//! Discord's emoji list, as `scripts/discord-emoji-names` wrote it, indexed
//! once. Every name and glyph is borrowed from the embedded text, and the
//! index holds positions alone.

use std::{ops::Range, sync::OnceLock};

/// A line for each emoji; the script says how one reads.
static DATA: &str = include_str!("discord.txt");

/// Discord's categories that hold emoji, in its order.
pub const CATEGORIES: usize = 8;

/// One emoji of the list, a skin tone variant included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emoji(u16);

struct Index {
    /// Where each emoji's line starts in [`DATA`], in the list's order.
    lines: Box<[u32]>,
    /// Where each name starts in [`DATA`], sorted by the name.
    names: Box<[u32]>,
    /// The emoji, sorted by glyph without its variation selectors.
    glyphs: Box<[u16]>,
    categories: [Range<u16>; CATEGORIES],
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let at = |part: &str| (part.as_ptr() as usize - DATA.as_ptr() as usize) as u32;
        let mut lines = Vec::new();
        let mut names = Vec::new();
        let mut categories: [Range<u16>; CATEGORIES] = std::array::from_fn(|_| 0..0);
        let mut category = None::<usize>;
        for line in DATA.lines() {
            if let Some(name) = line.strip_prefix('=') {
                // The headings come in Discord's order, those in none last.
                category = (name != "other").then(|| category.map_or(0, |last| last + 1));
                if let Some(category) = category {
                    categories[category] = lines.len() as u16..lines.len() as u16;
                }
                continue;
            }
            lines.push(at(line));
            if let Some(category) = category {
                categories[category].end = lines.len() as u16;
            }
            names.extend(parts(line).2.map(at));
        }
        names.sort_unstable_by_key(|&start| name_at(start));
        let mut glyphs: Vec<u16> = (0..lines.len() as u16).collect();
        glyphs.sort_unstable_by(|&a, &b| {
            let glyph = |emoji: u16| parts(line_at(lines[usize::from(emoji)])).1;
            plain(glyph(a)).cmp(plain(glyph(b)))
        });
        Index {
            lines: lines.into(),
            names: names.into(),
            glyphs: glyphs.into(),
            categories,
        }
    })
}

fn line_at(start: u32) -> &'static str {
    let rest = &DATA[start as usize..];
    rest.split_once('\n').map_or(rest, |(line, _)| line)
}

fn name_at(start: u32) -> &'static str {
    let rest = &DATA[start as usize..];
    rest.find([' ', '\n']).map_or(rest, |end| &rest[..end])
}

/// A line's skin tones (empty but on a variant), its glyph and its names.
fn parts(
    line: &'static str,
) -> (
    &'static str,
    &'static str,
    impl Iterator<Item = &'static str>,
) {
    let mut words = line.split(' ');
    let first = words.next().unwrap_or_default();
    let (tones, glyph) = match first.strip_prefix('~') {
        Some(tones) => (tones, words.next().unwrap_or_default()),
        None => ("", first),
    };
    (
        tones,
        glyph,
        words.take_while(|word| !word.starts_with('@')),
    )
}

/// A glyph without U+FE0F, which Discord's servers and clients may leave out.
fn plain(glyph: &str) -> impl Iterator<Item = char> {
    glyph.chars().filter(|&point| point != '\u{FE0F}')
}

impl Emoji {
    fn line(self) -> &'static str {
        line_at(index().lines[usize::from(self.0)])
    }

    /// The emoji itself, as Discord writes it.
    pub fn glyph(self) -> &'static str {
        parts(self.line()).1
    }

    /// The names Discord knows it by, the one it shows first.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        parts(self.line()).2
    }

    /// The name Discord shows.
    pub fn name(self) -> &'static str {
        self.names().next().unwrap_or_default()
    }

    /// A digit from 1 (light) to 5 (dark) for each person a variant tones;
    /// empty for an emoji that's no variant.
    fn tones(self) -> &'static str {
        parts(self.line()).0
    }

    /// Whether it's newer than the emoji font Icebreak carries, which leaves
    /// the drawing of it to the system's fonts.
    pub fn newer(self) -> bool {
        self.line().contains(" @")
    }

    /// The emoji a variant tones, or the emoji itself.
    pub fn base(mut self) -> Self {
        while !self.tones().is_empty() {
            self = Self(self.0 - 1);
        }
        self
    }

    /// The variant with skin tone `tone`, 1 to 5, when the emoji has one.
    pub fn toned(self, tone: u8) -> Option<Self> {
        let base = self.base();
        let count = index().lines.len() as u16;
        (base.0 + 1..count)
            .map(Self)
            .map_while(|variant| Some((variant, variant.tones())).filter(|(_, t)| !t.is_empty()))
            .find(|(_, tones)| tones.as_bytes() == [b'0' + tone])
            .map(|(variant, _)| variant)
    }

    /// Whether any of its names, or the glyph, holds `query`, lowercase.
    pub fn matches(self, query: &str) -> bool {
        self.glyph().contains(query) || self.names().any(|name| name.contains(query))
    }
}

/// The emoji of the `category`th of Discord's categories, without their skin
/// tone variants, in Discord's order.
pub fn category(category: usize) -> impl Iterator<Item = Emoji> {
    index().categories[category]
        .clone()
        .map(Emoji)
        .filter(|emoji| emoji.tones().is_empty())
}

/// The emoji Discord names `name`, exactly as written: its names are lowercase.
/// `thumbsup::skin-tone-3` is a variant's too.
pub fn by_name(name: &str) -> Option<Emoji> {
    if let Some((base, tone)) = name.split_once("::skin-tone-") {
        let tone = tone.parse().ok().filter(|tone| (1..=5).contains(tone))?;
        return by_name(base)?.toned(tone);
    }
    let index = index();
    let found = index
        .names
        .binary_search_by_key(&name, |&start| name_at(start))
        .ok()?;
    let start = index.names[found];
    let line = index.lines.partition_point(|&line| line <= start);
    Some(Emoji((line - 1) as u16))
}

/// The emoji written `glyph`, with or without its variation selectors.
pub fn by_glyph(glyph: &str) -> Option<Emoji> {
    let glyphs = &index().glyphs;
    let found = glyphs
        .binary_search_by(|&emoji| plain(Emoji(emoji).glyph()).cmp(plain(glyph)))
        .ok()?;
    Some(Emoji(glyphs[found]))
}

/// The bytes the index keeps beside the embedded text.
#[cfg(test)]
pub(super) fn index_bytes() -> (usize, usize) {
    let index = index();
    let held = size_of_val(&*index.lines)
        + size_of_val(&*index.names)
        + size_of_val(&*index.glyphs)
        + size_of::<Index>();
    (held, DATA.len())
}

#[cfg(test)]
pub(super) fn all() -> impl Iterator<Item = Emoji> {
    (0..index().lines.len() as u16).map(Emoji)
}
