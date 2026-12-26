//! A code block's frame: the language over it (as typed, or as guessed with
//! "(guessed)" after it), a Copy button while the pointer is on it, line numbers when Settings asks, and
//! a fold for a long block when Collapse long messages is on. The colours come
//! from `highlight`, and only the text shown is handed to Rune.

use std::{fmt::Write as _, rc::Rc};

use icebreak_text::i18n::tr;
use rune::{Color, ColorSpan, El, Family, Tx, col, row, text};

use super::{guess, highlight, palette::Palette};
use crate::{
    look::{Look, type_},
    window::Window,
};

/// A block this many lines long folds, to `CUT` lines, like a long message.
const TALL: usize = 15;
const CUT: usize = 12;
/// Line numbers need more lines than this.
const NUMBERED: usize = 3;

/// What a block says its language is.
pub struct Language<'a> {
    /// As the sender typed it, or as it was guessed.
    pub name: &'a str,
    pub guessed: bool,
}

/// The language of a fence: the one typed, or a guess for a fence with none.
pub fn language<'a>(typed: Option<&'a str>, text: &str) -> Option<Language<'a>> {
    match typed {
        Some(name) if !name.is_empty() => Some(Language {
            name,
            guessed: false,
        }),
        _ => guess::language(text).map(|name| Language {
            name,
            guessed: true,
        }),
    }
}

/// The block over `text`, which is `id`'s to copy and fold.
pub fn block(
    w: &Window,
    id: &str,
    ink: Color,
    language: Option<&Language<'_>>,
    palette: &Palette,
    text_: &str,
) -> El {
    let look = &w.look;
    let lines = text_.lines().count().max(1);
    let fold = w.prefs.collapse_long() && lines > TALL;
    let more = format!("{id}/more");
    let folded = fold && !w.revealed.contains(&more);
    let shown = if folded { head(text_, CUT) } else { text_ };

    let lang = language.map_or(rune_highlights::Lang::PLAIN, |language| {
        if language.guessed {
            rune_highlights::Lang::from_name(language.name).unwrap_or(rune_highlights::Lang::PLAIN)
        } else {
            highlight::lang(language.name)
        }
    });
    let spans = highlight::spans(text_, lang, palette).map(|spans| clipped(spans, shown.len()));

    let numbered = w.prefs.code_line_numbers() && lines > NUMBERED;
    let style = w.look.size.body().family(Family::Mono);
    let mut body = text(shown.to_owned())
        .font(style)
        .color(ink)
        .selectable(true);
    if let Some(spans) = spans {
        body = body.color_spans_shared(spans);
    }
    let body = if numbered { body } else { body.wrap().w_full() };

    let code = if numbered {
        let gutter = text(numbers(shown.lines().count().max(1)))
            .font(style)
            .color(look.faint);
        // Long lines scroll sideways, so the numbers stay beside their lines.
        col()
            .w_full()
            .scroll_x()
            .child(row().gap(12.0).child(gutter).child(body))
    } else {
        body
    };
    let content = frame(w, id, language, text_, code);
    if fold {
        content.child(fold_toggle(look, id, more, folded, lines))
    } else {
        content
    }
}

/// `body` in the block's frame: over the language and the Copy button, which
/// copies `source`.
pub fn frame(w: &Window, id: &str, language: Option<&Language<'_>>, source: &str, body: El) -> El {
    let look = &w.look;
    let label = language.map(|language| {
        text(if language.guessed {
            format!("{} {}", language.name, tr("(guessed)"))
        } else {
            language.name.to_owned()
        })
        .font(type_::SMALL)
        .color(look.muted)
    });
    col()
        .w_full()
        .gap(4.0)
        .padding(10.0)
        .fill(look.rail)
        .border(1.0, look.line)
        .radius(6.0)
        .hover_group()
        .children(label)
        .child(body)
        .child(
            row()
                .w_full()
                .absolute(0.0, 0.0)
                .padding(5.0)
                .justify_end()
                .child(copy_button(w, id, source)),
        )
}

/// The Copy button, in the block's corner so that it takes no line of its
/// own. A finger has no pointer to bring it out, and always sees it.
fn copy_button(w: &Window, id: &str, code: &str) -> El {
    let look = &w.look;
    let copied_key = format!("{id}/copied");
    let copied = w.revealed.contains(&copied_key);
    let whole: Rc<str> = Rc::from(code);
    row()
        .key(format!("{id}/copy"))
        .role("button")
        .label(tr("Copy code"))
        .focusable(true)
        .px(8.0)
        .py(2.0)
        .radius(4.0)
        .fill(look.panel)
        .border(1.0, look.line)
        .hover(look.hover)
        .group_opacity(if w.fingers() { 1.0 } else { 0.0 }, 1.0)
        .child(
            text(if copied { tr("Copied") } else { tr("Copy") })
                .font(type_::SMALL)
                .color(if copied { look.accent } else { look.muted }),
        )
        .on_press(move |w: &mut Window, tx: &mut Tx| {
            tx.copy(&*whole);
            w.revealed.insert(copied_key.clone());
        })
}

fn fold_toggle(look: &Look, id: &str, more: String, folded: bool, lines: usize) -> El {
    text(if folded {
        tr("Show more")
    } else {
        tr("Show less")
    })
    .key(format!("{id}/fold"))
    .role("button")
    .label(format!("{lines}"))
    .focusable(true)
    .font(type_::SMALL)
    .color(look.accent)
    .on_press(move |w: &mut Window| {
        if !w.revealed.remove(&more) {
            w.revealed.insert(more.clone());
        }
    })
}

/// `1` to `count` a line, right-aligned in the monospace.
fn numbers(count: usize) -> String {
    let width = count.to_string().len();
    let mut all = String::with_capacity(count * (width + 1));
    for n in 1..=count {
        if n > 1 {
            all.push('\n');
        }
        let _ = write!(all, "{n:>width$}");
    }
    all
}

/// The first `lines` lines of `text`.
fn head(text: &str, lines: usize) -> &str {
    text.match_indices('\n')
        .nth(lines - 1)
        .map_or(text, |(at, _)| &text[..at])
}

/// `spans` as far as `len` bytes of the text.
fn clipped(spans: Rc<[ColorSpan]>, len: usize) -> Rc<[ColorSpan]> {
    if spans.last().is_none_or(|last| last.end as usize <= len) {
        return spans;
    }
    spans
        .iter()
        .filter(|span| (span.start as usize) < len)
        .map(|span| ColorSpan::new(span.start, span.end.min(len as u32), span.color))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_language_wins_and_a_guess_is_marked() {
        let typed = language(Some("rust"), "{\"a\":1}").unwrap();
        assert!(!typed.guessed && typed.name == "rust");
        let guessed = language(None, "{\"a\":1}").unwrap();
        assert!(guessed.guessed && guessed.name == "json");
        assert!(language(None, "some words").is_none());
    }

    #[test]
    fn folding_keeps_whole_lines_and_clips_the_spans() {
        let text = "a\nbb\nccc\ndddd";
        assert_eq!(head(text, 2), "a\nbb");
        assert_eq!(head(text, 9), text);
        let spans: Rc<[ColorSpan]> = Rc::from(vec![
            ColorSpan::new(0, 1, Color::WHITE),
            ColorSpan::new(2, 9, Color::WHITE),
            ColorSpan::new(10, 13, Color::WHITE),
        ]);
        let clip = clipped(spans.clone(), 5);
        assert_eq!(clip.len(), 2);
        assert_eq!(clip[1].end, 5);
        assert!(Rc::ptr_eq(&clipped(spans.clone(), 99), &spans));
    }
}
