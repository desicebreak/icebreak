//! One of a few, side by side in one card: the segmented control settings,
//! dialogs and tabs choose with.

use rune::{El, row, text};

use crate::{
    look::{Look, type_},
    window::Window,
};

/// One segment: its key, its words, and whether it's the chosen one.
pub struct Segment {
    pub key: String,
    pub label: String,
    pub chosen: bool,
}

impl Segment {
    pub fn new(key: impl Into<String>, label: impl Into<String>, chosen: bool) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            chosen,
        }
    }
}

/// The card of `segments`, the chosen one lit; `press` hears the place of
/// the one pressed. They keep to their words' width, and wrap where the row
/// is too narrow for them all.
pub fn bar(
    w: &Window,
    segments: impl IntoIterator<Item = Segment>,
    press: impl Fn(&mut Window, usize) + Clone + 'static,
) -> El {
    card(&w.look).children(segments.into_iter().enumerate().map(|(at, segment)| {
        let press = press.clone();
        face(w, segment).on_press(move |w: &mut Window| press(w, at))
    }))
}

/// A [`bar`] as wide as what it's in, its segments sharing the width, and
/// closer together, so that a phone's row holds more of them.
pub fn wide(
    w: &Window,
    segments: impl IntoIterator<Item = Segment>,
    press: impl Fn(&mut Window, usize) + Clone + 'static,
) -> El {
    card(&w.look)
        .w_full()
        .children(segments.into_iter().enumerate().map(|(at, segment)| {
            let press = press.clone();
            face(w, segment)
                .px(6.0)
                .grow(1.0)
                .on_press(move |w: &mut Window| press(w, at))
        }))
}

fn card(look: &Look) -> El {
    row()
        .role("radiogroup")
        .flex_wrap()
        .padding(3.0)
        .gap(2.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .border(1.0, look.line)
}

fn face(w: &Window, segment: Segment) -> El {
    let look = &w.look;
    let Segment { key, label, chosen } = segment;
    let (ground, ink) = if chosen {
        (look.accent, look.on_accent)
    } else {
        (look.field, look.secondary)
    };
    row()
        .key(key)
        .role("radio")
        .label(label.as_str())
        .focusable(true)
        .h(w.tap(28.0))
        .px(12.0)
        .center()
        .radius(6.0)
        .fill(ground)
        .hover(if chosen { ground } else { look.hover })
        .child(text(label).font(type_::SMALL).color(ink))
}
