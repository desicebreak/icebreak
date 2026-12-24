//! What Icebreak draws of a message's code beyond Discord's plain monospace,
//! behind Settings' Extra formatting: colours by language (one guessed for a
//! fence with none), a frame with the language, Copy, line numbers and a fold,
//! diagrams in `mermaid` fences, and math in `math` and `latex` fences and
//! between `$$`. Discord shows all of it as the text typed, so the text is
//! never changed, and Copy gives it as typed.
//!
//! The message view hands over a fence's language and text ([`block`]) and
//! a formula ([`formula`]); everything else stays here. Colours
//! are made for blocks as they are built, which are the rows on screen;
//! diagrams are made on a thread of their own and drawn when they arrive
//! (docs/discord/messages.md has the limits).

mod chrome;
mod guess;
mod highlight;
mod jobs;
mod math;
mod mermaid;
mod palette;

use std::cell::RefCell;

use rune::{Color, El, Span, Waker, el, rich};

use self::{jobs::Status, palette::Palette};
use crate::{look::Look, window::Window};

/// Settings' Extra formatting, on unless it is turned off.
pub fn enabled(w: &Window) -> bool {
    w.prefs.extra_formatting()
}

/// The window's waker, which a finished diagram wakes.
pub fn set_waker(waker: Waker) {
    jobs::set_waker(waker);
}

/// Called each frame: true when a formula finished and the rows that drew
/// it must build again.
pub fn poll() -> bool {
    math::changed()
}

/// What a message's body view depends on besides its text: the settings that
/// change how code is drawn, the theme's colours, and how many diagrams have
/// finished (for messages with a mermaid fence). Zero for a message with no
/// fence and no `$$`.
pub fn stamp(w: &Window, body: &str) -> u64 {
    let has_fence = body.contains("```");
    if !has_fence && !body.contains("$$") {
        return 0;
    }
    let flags = u64::from(enabled(w))
        | u64::from(w.prefs.code_line_numbers()) << 1
        | u64::from(w.prefs.collapse_long()) << 2;
    let jobs = if has_fence
        && body
            .as_bytes()
            .windows(7)
            .any(|bytes| bytes.eq_ignore_ascii_case(b"mermaid"))
    {
        jobs::epoch() << 3
    } else {
        0
    };
    flags ^ jobs ^ palette(&w.look).key.rotate_left(17)
}

/// `look`'s palette, kept while the theme is.
fn palette(look: &Look) -> Palette {
    thread_local! {
        static LAST: RefCell<Option<([f32; 7], Palette)>> = const { RefCell::new(None) };
    }
    let sign = [
        look.rail,
        look.text,
        look.accent,
        look.muted,
        look.secondary,
        look.danger,
        look.raised,
    ]
    .map(Color::luminance);
    LAST.with_borrow_mut(|last| match last {
        Some((seen, palette)) if *seen == sign => *palette,
        _ => {
            let made = Palette::of(look);
            *last = Some((sign, made));
            made
        }
    })
}

/// The block of code `text`, typed with `lang` after its fence, at byte `at`
/// of message `item`.
pub fn block(w: &Window, item: &str, at: usize, ink: Color, lang: Option<&str>, text: &str) -> El {
    if !enabled(w) {
        return plain(w, ink, text);
    }
    let id = format!("{item}/code/{at}");
    let palette = palette(&w.look);
    let kind = |name: &str| lang.is_some_and(|lang| lang.eq_ignore_ascii_case(name));
    if kind("mermaid")
        && let Some(el) = diagram(w, &id, ink, &palette, text)
    {
        return el;
    }
    if (kind("math") || kind("latex"))
        && let Some(el) = math::display(&w.look, ink, text)
    {
        return el;
    }
    let language = chrome::language(lang, text);
    chrome::block(w, &id, ink, language.as_ref(), &palette, text)
}

/// The formula `tex`, as display math.
pub fn formula(w: &Window, ink: Color, tex: &str) -> El {
    math::display(&w.look, ink, tex).unwrap_or_else(|| plain(w, ink, tex))
}

/// Code as Discord shows it: monospace, with no colours.
fn plain(w: &Window, ink: Color, text: &str) -> El {
    let look = &w.look;
    rich(text.to_owned(), vec![Span::new(0, text.len()).mono()])
        .font(look.size.body())
        .color(ink)
        .padding(10.0)
        .fill(look.rail)
        .radius(6.0)
        .selectable(true)
        .wrap()
        .w_full()
}

/// The diagram `source`, once it's made: its source shows while it is made,
/// and for good when it can't be.
fn diagram(w: &Window, id: &str, ink: Color, palette: &Palette, source: &str) -> Option<El> {
    if source.len() > mermaid::MAX_BYTES {
        return None;
    }
    let scale = 2.0;
    let key = mermaid::key(source, palette, scale);
    let status = jobs::lookup(key).unwrap_or_else(|| {
        let Some(cleaned) = mermaid::admit(source) else {
            return Status::Failed;
        };
        let colours = mermaid::Colours::of(&w.look);
        jobs::request(key, move || mermaid::picture(&cleaned, &colours, scale))
    });
    match status {
        Status::Ready(picture) => {
            let (width, height) = (picture.width as f32 / scale, picture.height as f32 / scale);
            // As wide as the room gives, to its own size.
            let image = el()
                .key(format!("{id}/diagram"))
                .role("img")
                .label(source.trim().to_owned())
                .aspect_fit(width / height)
                .max_w(width)
                .max_h(height)
                .pixels(&picture.pixels);
            let language = chrome::Language {
                name: "mermaid",
                guessed: false,
            };
            Some(chrome::frame(w, id, Some(&language), source, image))
        }
        Status::Pending => {
            let language = chrome::Language {
                name: "mermaid",
                guessed: false,
            };
            Some(chrome::block(w, id, ink, Some(&language), palette, source))
        }
        Status::Failed => None,
    }
}
