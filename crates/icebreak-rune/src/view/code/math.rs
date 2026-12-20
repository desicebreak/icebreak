//! LaTeX math in ```` ```math ```` and ```` ```latex ```` fences and between
//! `$$` and `$$`, never a lone `$` (prices and shell variables stay text).
//! Rune draws it: its RaTeX module runs in an interpreter with its own caps
//! (16 KiB of source, a fuel budget, 16 MiB of memory, 250 ms) on a worker
//! of its own that starts with the first formula, and a formula it can't
//! read shows as the source in a code block. Nothing is loaded before the
//! first formula is built.
//!
//! RaTeX has no macros that reach files, but a message has no business
//! defining or expanding macros, so TeX that names one of the commands below
//! is turned away before Rune sees it, as is TeX nested past 32 braces.

use std::{
    cell::OnceCell,
    sync::atomic::{AtomicBool, Ordering},
};

use rune::{Color, El, col};
use rune_kit_core::{Markdown, MarkdownStyle, math};

use super::jobs;
use crate::look::Look;

/// The most TeX a formula may be, as Rune's own cap.
const MAX_BYTES: usize = 16 * 1024;
/// The most a `$$` pair may hold.
const MAX_INLINE: usize = 4 * 1024;
const MAX_DEPTH: usize = 32;
/// Commands that define, expand or reach outside the formula.
const BANNED: [&str; 24] = [
    "def",
    "gdef",
    "edef",
    "xdef",
    "let",
    "futurelet",
    "newcommand",
    "renewcommand",
    "providecommand",
    "newenvironment",
    "renewenvironment",
    "DeclareMathOperator",
    "newcount",
    "input",
    "include",
    "includegraphics",
    "usepackage",
    "read",
    "write",
    "openin",
    "openout",
    "csname",
    "expandafter",
    "catcode",
];

thread_local! {
    /// This window's part in math: its wake and what it has seen finish.
    static CLIENT: OnceCell<math::Client> = const { OnceCell::new() };
}
static USED: AtomicBool = AtomicBool::new(false);

/// True once after a formula finished rendering, so what drew it builds again.
pub fn changed() -> bool {
    USED.load(Ordering::Acquire)
        && CLIENT.with(|client| client.get().is_some_and(math::Client::changed))
}

fn join() {
    CLIENT.with(|slot| {
        slot.get_or_init(|| {
            USED.store(true, Ordering::Release);
            let client = math::Client::default();
            if let Some(waker) = jobs::waker() {
                client.set_waker(waker);
            }
            client
        });
    });
}

/// The formula `tex` as display math in `ink`, or none when it is turned
/// away. The element shows `tex` as code until Rune has drawn it.
pub fn display(look: &Look, ink: Color, tex: &str) -> Option<El> {
    if !admit(tex) {
        return None;
    }
    join();
    let style = MarkdownStyle::neutral(super::palette::Palette::dark(look)).text(ink);
    let fence = format!("```math\n{}\n```", tex.trim());
    Some(col().w_full().child(Markdown::new(fence).render(&style)))
}

/// Whether `tex` may go to Rune.
pub fn admit(tex: &str) -> bool {
    !tex.trim().is_empty() && tex.len() <= MAX_BYTES && depth(tex) <= MAX_DEPTH && !banned(tex)
}

/// How deep the braces nest.
fn depth(tex: &str) -> usize {
    let (mut now, mut deepest) = (0usize, 0usize);
    let mut bytes = tex.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'{' => {
                now += 1;
                deepest = deepest.max(now);
            }
            b'}' => now = now.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

fn banned(tex: &str) -> bool {
    tex.split('\\').skip(1).any(|after| {
        let name_end = after
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(after.len());
        BANNED.contains(&&after[..name_end])
    })
}

/// A message's text, apart into text and the formulas between `$$`.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    Text(&'a str),
    Math(&'a str),
}

/// `text` as pieces when a `$$ ... $$` pair is in it: the opener is followed
/// by something that isn't a space and the closer follows something that
/// isn't, the pair holds at most 4 KiB, and neither is escaped or inside
/// inline code.
pub fn pieces(text: &str) -> Option<Vec<Piece<'_>>> {
    if !text.contains("$$") {
        return None;
    }
    let bytes = text.as_bytes();
    let mut pieces = Vec::new();
    let (mut at, mut start) = (0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => at = after_code(text, at),
            b'$' if bytes.get(at + 1) == Some(&b'$') => {
                if let Some(end) = closer(text, at + 2) {
                    if start < at {
                        pieces.push(Piece::Text(&text[start..at]));
                    }
                    pieces.push(Piece::Math(&text[at + 2..end]));
                    (at, start) = (end + 2, end + 2);
                } else {
                    at += 2;
                }
            }
            _ => at += 1,
        }
    }
    if pieces.is_empty() {
        return None;
    }
    if start < text.len() {
        pieces.push(Piece::Text(&text[start..]));
    }
    Some(pieces)
}

/// Past the code span or run of backticks that starts at `at`.
fn after_code(text: &str, at: usize) -> usize {
    let run = text[at..].bytes().take_while(|&b| b == b'`').count();
    let ticks = &text[at..at + run];
    text[at + run..]
        .find(ticks)
        .map_or(at + run, |end| at + run + end + run)
}

/// Where the `$$` closing a formula that starts at `from` is.
fn closer(text: &str, from: usize) -> Option<usize> {
    let first = text[from..].chars().next()?;
    if first.is_whitespace() || first == '$' {
        return None;
    }
    let limit = text.floor_char_boundary((from + MAX_INLINE).min(text.len()));
    let mut at = from;
    while at < limit {
        let found = text[at..limit].find("$$")?;
        let end = at + found;
        let before = text[..end].chars().next_back()?;
        if !before.is_whitespace() && before != '\\' && end > from {
            return Some(end);
        }
        at = end + 2;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dollar_pairs_make_math_between_text() {
        let p = pieces("a $$x^2$$ b").unwrap();
        assert_eq!(
            p,
            [Piece::Text("a "), Piece::Math("x^2"), Piece::Text(" b")]
        );
        let p = pieces("$$\\frac{a}{b}$$").unwrap();
        assert_eq!(p, [Piece::Math("\\frac{a}{b}")]);
        let p = pieces("$$a$$ and $$b$$").unwrap();
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn a_single_dollar_and_prices_stay_text() {
        assert!(pieces("$5 and $6").is_none());
        assert!(pieces("costs $$ 5").is_none());
        assert!(pieces("$$ spaced$$").is_none());
        assert!(pieces("$$spaced $$").is_none());
        assert!(pieces("`$$x$$`").is_none());
        assert!(pieces("\\$$x$$").is_none());
        assert!(pieces("no pair $$ here").is_none());
    }

    #[test]
    fn a_pair_is_cut_off_at_four_kib() {
        let long = format!("$${}$$", "x".repeat(MAX_INLINE + 1));
        assert!(pieces(&long).is_none());
        let fits = format!("$${}$$", "x".repeat(MAX_INLINE - 4));
        assert!(pieces(&fits).is_some());
    }

    #[test]
    fn macros_files_depth_and_size_are_turned_away() {
        assert!(admit("\\frac{a}{b} + \\sqrt{x}"));
        for bad in [
            "\\newcommand{\\x}{y}",
            "\\def\\a{b}",
            "\\input{file}",
            "x \\write18{ls}",
            "\\expandafter\\a\\b",
            "\\let\\a\\b",
        ] {
            assert!(!admit(bad), "{bad}");
        }
        assert!(admit("\\defined x"), "only whole command names count");
        assert!(admit(&format!("{}x{}", "{".repeat(32), "}".repeat(32))));
        assert!(!admit(&format!("{}x{}", "{".repeat(33), "}".repeat(33))));
        assert!(!admit(&"x".repeat(MAX_BYTES + 1)));
        assert!(!admit("   "));
    }
}
