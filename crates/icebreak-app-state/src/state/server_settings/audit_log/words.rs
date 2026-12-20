//! The pieces a line is made of, and how they are told apart.

/// A piece of a sentence: plain, in bold, or a time in bold, which the
/// screen words as "Today at 16:20".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span<'a> {
    Text(&'a str),
    Bold(&'a str),
    /// Unix seconds.
    Time(u64),
}

/// Marks bold in [`Words`], and a time's start and end.
pub const BOLD: char = '\u{1}';
pub const TIME: char = '\u{2}';

/// A sentence of Audit Log's, held as one string: a row holds only this,
/// not a string for each of its pieces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words(pub String);

impl Words {
    pub fn new(pieces: Vec<Piece>) -> Self {
        let mut words = String::new();
        // The marks can't come from Discord's names.
        let push = |words: &mut String, text: &str| {
            words.extend(text.chars().filter(|c| *c != BOLD && *c != TIME));
        };
        for piece in pieces {
            match piece {
                Piece::Text(text) => push(&mut words, &text),
                Piece::Bold(text) => {
                    words.push(BOLD);
                    push(&mut words, &text);
                    words.push(BOLD);
                }
                Piece::Time(seconds) => {
                    words.push(TIME);
                    words.push_str(&seconds.to_string());
                    words.push(TIME);
                }
            }
        }
        words.shrink_to_fit();
        Self(words)
    }

    /// The sentence's pieces, in order.
    pub fn spans(&self) -> impl Iterator<Item = Span<'_>> {
        let mut rest = self.0.as_str();
        std::iter::from_fn(move || {
            let mut chars = rest.chars();
            let mark = chars.next()?;
            let (inside, after) = if mark == BOLD || mark == TIME {
                let inside = chars.as_str();
                let end = inside.find(mark).unwrap_or(inside.len());
                (&inside[..end], inside.get(end + 1..).unwrap_or_default())
            } else {
                let end = rest.find([BOLD, TIME]).unwrap_or(rest.len());
                (&rest[..end], &rest[end..])
            };
            rest = after;
            Some(match mark {
                BOLD => Span::Bold(inside),
                TIME => Span::Time(inside.parse().unwrap_or_default()),
                _ => Span::Text(inside),
            })
        })
    }
}

/// A piece of a sentence as it's made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Bold(String),
    Time(u64),
}
