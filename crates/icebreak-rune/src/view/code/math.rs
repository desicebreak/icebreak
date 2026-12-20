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

#[cfg(test)]
mod tests {
    use super::*;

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
