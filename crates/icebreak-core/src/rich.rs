//! The rich text every chat network's messages come to before a window draws
//! them: blocks of styled inline pieces, with no network's syntax left in it.
//!
//! Discord's Markdown ([`crate::discord_markdown`]) and Matrix's CommonMark
//! ([`crate::matrix_markdown`]) both parse into it, and a window draws it
//! without knowing which. Every piece of text borrows the message it came
//! from, so a parse allocates the pieces' lists and nothing for their text.

use std::borrow::Cow;

/// A message, or a part of one, as blocks in order.
#[derive(Debug, Default, PartialEq)]
pub struct RichText<'a> {
    pub blocks: Vec<Block<'a>>,
    /// The addresses its inlines link to, by [`Inline::link`].
    pub links: Vec<Link<'a>>,
    /// Where each spoiler is in the text, with its `||`; its inlines
    /// number them from 1, in order.
    pub spoilers: Vec<std::ops::Range<u32>>,
    /// Whether it uses what Discord's own app doesn't draw: tables, task
    /// lists and the colour of a colour's code. A window may draw these
    /// or not, as its settings say; this says whether a sender should be
    /// told that others may not see them.
    pub extras: bool,
}

/// A line or lines of the message that stand apart from the rest.
#[derive(Debug, PartialEq)]
pub struct Block<'a> {
    pub kind: Kind<'a>,
    /// Inside a quote, behind its bar.
    pub quoted: bool,
    /// What it says, with the line breaks typed in it. A code block's text
    /// is in its kind instead, and a table's in its cells.
    pub inlines: Vec<Inline<'a>>,
}

#[derive(Debug, PartialEq)]
pub enum Kind<'a> {
    /// Lines of text.
    Paragraph,
    /// `#` to `###`, 1 to 3.
    Heading(u8),
    Subtext,
    /// One line of a list.
    Item {
        /// How far in it is, 0 at the outermost.
        depth: u8,
        marker: Marker,
        /// A task's box: whether it is ticked.
        task: Option<bool>,
    },
    /// Fenced code: its language when typed, and its text as typed.
    Code {
        lang: Option<&'a str>,
        text: Cow<'a, str>,
        /// Where its text starts in the message, which tells blocks apart.
        at: u32,
    },
    Table(Table<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    /// The number the item has: its list's first as typed, then one more each.
    Number(u64),
}

#[derive(Debug, PartialEq)]
pub struct Table<'a> {
    pub align: Vec<Align>,
    pub header: Vec<Vec<Inline<'a>>>,
    pub rows: Vec<Vec<Vec<Inline<'a>>>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A piece of text, or a thing in it, in one style.
#[derive(Clone, Debug, PartialEq)]
pub struct Inline<'a> {
    pub item: Item<'a>,
    pub style: Style,
    /// Where it leads, in [`RichText::links`].
    pub link: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item<'a> {
    Text(&'a str),
    /// Code in a line, as typed.
    Code(&'a str),
    Break,
    /// A tag the network writes in its own syntax, such as Discord's `<@1>`:
    /// where it is in the message. Only a parse of the network's own text
    /// finds these; see [`crate::discord_markdown::tags`].
    Tag {
        at: u32,
        len: u32,
    },
    /// A [`Mark`] of the message, by its place in the list given.
    Mark(u32),
    /// A formula, as `$$x^2$$` writes it: the text between the signs.
    /// An extra.
    Math(&'a str),
}

/// The colour a code span's text writes, as `0xrrggbb`, when it is only a
/// `#rgb` or `#rrggbb` code: what a window may draw a swatch of.
pub fn swatch(code: &str) -> Option<u32> {
    let hex = code.strip_prefix('#')?;
    if !matches!(hex.len(), 3 | 6) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(hex, 16).ok()?;
    if hex.len() == 6 {
        return Some(value);
    }
    let nibble = |shift: u32| ((value >> shift) & 0xf) * 0x11;
    Some(nibble(8) << 16 | nibble(4) << 8 | nibble(0))
}

/// What an inline is styled with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    bits: u8,
    /// The spoiler it is in, from 1; 0 for none.
    pub spoiler: u16,
}

impl Style {
    pub const BOLD: u8 = 1;
    pub const ITALIC: u8 = 2;
    pub const UNDERLINE: u8 = 4;
    pub const STRIKE: u8 = 8;

    pub fn with(self, bit: u8) -> Self {
        Self {
            bits: self.bits | bit,
            ..self
        }
    }

    pub fn in_spoiler(self, number: u16) -> Self {
        Self {
            spoiler: number,
            ..self
        }
    }

    pub fn bold(self) -> bool {
        self.bits & Self::BOLD != 0
    }

    pub fn italic(self) -> bool {
        self.bits & Self::ITALIC != 0
    }

    pub fn underline(self) -> bool {
        self.bits & Self::UNDERLINE != 0
    }

    pub fn strike(self) -> bool {
        self.bits & Self::STRIKE != 0
    }
}

/// Where a link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link<'a> {
    pub dest: &'a str,
    /// Its text isn't its address, so a click asks before going there.
    pub masked: bool,
    /// The site its text shows, when that is another than the address's.
    pub shown_site: Option<Box<str>>,
}

impl<'a> Link<'a> {
    pub fn new(dest: &'a str) -> Self {
        Self {
            dest,
            masked: false,
            shown_site: None,
        }
    }

    /// Reads the link as one whose text is `shown`: masked when that isn't
    /// its address.
    pub fn show(&mut self, shown: &str) {
        self.masked = crate::links::openable(self.dest) && !crate::links::shows(shown, self.dest);
        self.shown_site = if self.masked {
            crate::link_host::mismatch(shown, self.dest).map(|found| found.shown.into())
        } else {
            None
        };
    }

    /// What a press reports, as the window's links go by: the address,
    /// or [`crate::links::LEAVE`] with it for a masked link.
    pub fn id(&self) -> std::borrow::Cow<'a, str> {
        match (&self.shown_site, self.masked) {
            (Some(site), true) => {
                std::borrow::Cow::Owned(format!("{}{site}/{}", crate::links::LEAVE_AS, self.dest))
            }
            (None, true) => {
                std::borrow::Cow::Owned(format!("{}{}", crate::links::LEAVE, self.dest))
            }
            _ => std::borrow::Cow::Borrowed(self.dest),
        }
    }
}

/// A place in a message's text that is something else than the words there:
/// a mention, an emoji or a time a network wrote as a tag and the message
/// shows as text. It stands for the `len` bytes from `at`, and the parser
/// treats those as one piece, whatever they say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub at: u32,
    pub len: u32,
    pub what: Marked,
}

impl Mark {
    pub fn range(&self) -> std::ops::Range<usize> {
        self.at as usize..(self.at + self.len) as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marked {
    /// Someone, a role, a channel or everyone, by its place in the
    /// message's mentions.
    Mention(u32),
    /// A custom emoji, by its place in the message's emoji.
    Emoji(u32),
    /// A time, which shows as the text there.
    Time,
    /// A slash command, which shows as the text there.
    Command,
    /// A place in a server, such as its channel browser.
    Navigation,
}

/// A formula that starts at `at` in `text`: `$$`, text that starts and ends
/// with something that isn't a space, and `$$`, in at most 4 KiB. Its text's
/// range and where it ends.
pub fn formula(text: &str, at: usize) -> Option<(std::ops::Range<usize>, usize)> {
    const LIMIT: usize = 4096;
    let from = at + 2;
    if !text.get(at..)?.starts_with("$$") {
        return None;
    }
    let first = text[from..].chars().next()?;
    if first.is_whitespace() || first == '$' {
        return None;
    }
    let limit = text.floor_char_boundary((from + LIMIT).min(text.len()));
    let mut found = from;
    while found < limit {
        let close = found + text[found..limit].find("$$")?;
        let before = text[..close].chars().next_back()?;
        if !before.is_whitespace() && before != '\\' {
            return Some((from..close, close + 2));
        }
        found = close + 2;
    }
    None
}
