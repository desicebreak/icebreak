//! The small pieces the views share: buttons, a line, an avatar's
//! initials, a count pill. More come as the views that use them do.

use icebreak_model::chat::Presence;
use rune::{Color, El, col, el, row, text};

use crate::{
    icons,
    look::{Look, rgb, type_},
    motion,
    window::Window,
};

/// A picture's box, `width` by `height` where there is room. In the compact
/// layout it is as wide as its column, up to that, and keeps its shape.
pub fn media_box(w: &Window, el: El, width: f32, height: f32) -> El {
    if w.compact() {
        el.w_full()
            .max_w(width)
            .aspect_ratio(width / height.max(1.0))
    } else {
        el.size(width, height).max_w_full()
    }
}

/// Colours to pick one of, `default` first, each a square ticked while it's
/// `chosen`. With no `pick` they only show.
pub fn swatches(
    key: &str,
    default: u32,
    colors: &[u32],
    chosen: u32,
    pick: Option<fn(&mut Window, u32)>,
) -> El {
    let swatch = |name: &str, color: u32| {
        let mut cell = el()
            .key(format!("{key}/{name}"))
            .size(28.0, 28.0)
            .center()
            .radius(6.0)
            .fill(rgb(color));
        if chosen == color {
            cell = cell.child(rune::icon(&icons::CHECK, 16.0).color(rgb(0xffffff)));
        }
        if let Some(pick) = pick {
            cell = cell
                .role("button")
                .label(format!("#{color:06x}"))
                .focusable(true)
                .on_press(move |w: &mut Window| pick(w, color));
        }
        cell
    };
    let mut all = row()
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .child(swatch("default", default));
    for (index, &color) in colors.iter().enumerate() {
        all = all.child(swatch(&index.to_string(), color));
    }
    all
}

/// The mark over the picture of a video that plays when it's clicked, dark so
/// that it shows on any picture.
pub fn play_mark() -> El {
    el().size(56.0, 56.0)
        .radius(28.0)
        .center()
        .fill(rgb(0x000000).alpha(0.6))
        .child(crate::icons::draw(&crate::icons::PLAY, 28.0, rgb(0xffffff)))
}

/// How wide a menu is at most.
const MENU_WIDEST: f32 = 320.0;

/// How wide a menu of `rows` is, `least` or more: as its longest label needs,
/// each given with the room its row's icon and mark take beside it.
pub fn menu_width<'a>(least: f32, rows: impl IntoIterator<Item = (&'a str, f32)>) -> f32 {
    rows.into_iter()
        .map(|(label, beside)| {
            // The menu's own padding and border, and the row's.
            rune::text::measure(label, &[], type_::CONTEXT, None).0 + beside + 34.0
        })
        .fold(least, f32::max)
        .min(MENU_WIDEST)
        .ceil()
}

/// Rune sizes the outer menu to the room beside its anchor. Only the
/// viewport shrinks, leaving every action at its natural height.
pub fn menu_panel(look: &Look, key: &str, width: f32, rows: El) -> El {
    motion::menu(
        col()
            .key(key)
            .w(width)
            .padding(8.0)
            .radius(8.0)
            .fill(look.panel)
            .border(1.0, look.line)
            .child(
                col()
                    .key(format!("{key}/scroll"))
                    .w_full()
                    .shrink()
                    .min_h(0.0)
                    .scroll(rune::ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(rows),
            ),
    )
}

/// A short text centred line by line. Rune wraps a text to the left, so its
/// words are a wrapping row's.
pub fn centered(words: &str, font: rune::TextStyle, ink: rune::Color) -> El {
    row()
        .w_full()
        .label(words)
        .flex_wrap()
        .justify_center()
        .gap(font.size * 0.27)
        .children(
            words
                .split_whitespace()
                .map(|word| text(word).font(font).color(ink)),
        )
}

/// How a button looks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Primary,
    Plain,
    Danger,
}

/// A labelled button; `press` is none while it's unavailable.
pub fn button(
    look: &Look,
    key: &str,
    label: &str,
    kind: Kind,
    press: Option<fn(&mut Window)>,
) -> El {
    let enabled = press.is_some();
    button_with(look, key, label, kind, enabled, move |w| {
        if let Some(press) = press {
            press(w);
        }
    })
}

/// A labelled [`button`] taking any closure, which runs only while it's
/// `enabled`.
pub fn button_with(
    look: &Look,
    key: &str,
    label: &str,
    kind: Kind,
    enabled: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let (ground, ink) = match kind {
        Kind::Primary => (look.accent, look.on_accent),
        Kind::Plain => (look.button(), look.text),
        Kind::Danger => (look.danger, look.on_danger),
    };
    let mut button = row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(enabled)
        .h(36.0)
        .px(16.0)
        .center()
        .radius(8.0)
        .fill(if enabled { ground } else { ground.alpha(0.5) })
        .child(text(label).font(type_::ROW).color(ink));
    if enabled {
        button = button
            .hover(look.lift(ground))
            .press_scale(motion::PRESSED)
            .on_press(press);
    }
    button
}

/// A compact labelled button taking any closure.
pub fn small_button(
    look: &Look,
    key: impl Into<String>,
    label: impl Into<String>,
    kind: Kind,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let label = label.into();
    let (ground, ink) = match kind {
        Kind::Primary => (look.accent, look.on_accent),
        Kind::Plain => (look.button(), look.text),
        Kind::Danger => (look.danger, look.on_danger),
    };
    row()
        .key(key.into())
        .role("button")
        .label(label.as_str())
        .focusable(true)
        .h(30.0)
        .px(10.0)
        .center()
        .radius(6.0)
        .fill(ground)
        .hover(look.lift(ground))
        .press_scale(motion::PRESSED)
        .child(text(label).font(type_::SMALL).color(ink))
        .on_press(press)
}

/// A one-point line across, in the theme's line colour.
pub fn line(look: &Look) -> El {
    el().w_full().h(1.0).fill(look.line)
}

/// A white initial on a stable tint while no avatar picture is available.
pub fn initials(_look: &Look, name: &str, side: f32) -> El {
    const TINTS: [u32; 8] = [
        0xc2554d, 0xb86e22, 0x3a9357, 0x2b8a98, 0x4a74c9, 0x7a5fc9, 0xb34f8c, 0x646b7a,
    ];
    // Match the Iced palette and FNV-1a name hash without allocating a lowercase name.
    let mut hash = 0x811c_9dc5_u32;
    for ch in name.chars().flat_map(char::to_lowercase) {
        for byte in ch.encode_utf8(&mut [0; 4]).bytes() {
            hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
    }
    let letter: String = name
        .chars()
        .find(|c| c.is_alphanumeric())
        .into_iter()
        .collect();
    el().size(side, side)
        .radius(side / 2.0)
        .fill(rgb(TINTS[(hash >> 20) as usize % TINTS.len()]))
        .center()
        .child(
            text(letter.to_uppercase())
                .font(rune::TextStyle::new(side * 0.4, 500.0))
                .color(rgb(0xffffff)),
        )
}

/// A server's icon in the rail's shape, a rounded square, or its letters
/// while it has none.
pub fn server_icon(w: &Window, address: Option<&str>, name: &str, side: f32) -> El {
    w.icon(address, side, server_corner(side))
        .unwrap_or_else(|| server_letters(&w.look, name, side))
}

/// How round a server's icon is, `side` across.
pub fn server_corner(side: f32) -> f32 {
    side * 0.3
}

/// A server's letters where its icon would be: as many as `side` has room
/// for.
pub fn server_letters(look: &Look, name: &str, side: f32) -> El {
    let most = if side < 20.0 { 1 } else { 3 };
    let short: String = crate::rail::server_initials(name)
        .chars()
        .take(most)
        .collect();
    let size = if short.chars().count() < 3 {
        0.42
    } else {
        0.34
    };
    el().size(side, side)
        .radius(server_corner(side))
        .fill(look.raised)
        .center()
        .child(
            text(short)
                .font(rune::TextStyle::new(side * size, 500.0))
                .color(look.text),
        )
}

pub fn presence_color(look: &Look, presence: Presence) -> Color {
    match presence {
        Presence::Online | Presence::Mobile => rgb(0x43b581),
        Presence::Idle => rgb(0xfaa61a),
        Presence::DoNotDisturb => look.danger,
        Presence::Offline => look.muted,
    }
}

/// An avatar with an optional presence dot ringed by `ring`.
pub fn avatar(
    w: &Window,
    address: Option<&str>,
    name: &str,
    side: f32,
    presence: Option<Presence>,
    ring: Color,
) -> El {
    let look = &w.look;
    let face = el().size(side, side).child(
        w.icon(address, side, side / 2.0)
            .unwrap_or_else(|| initials(look, name, side)),
    );
    with_presence(face, look, side, presence, ring)
}

/// Paint presence last so decorations cannot cover it. The cutouts use
/// the same colour as the ring, including on a transparent avatar.
pub fn with_presence(
    face: El,
    look: &Look,
    side: f32,
    presence: Option<Presence>,
    ring: Color,
) -> El {
    let Some(status) = presence else { return face };
    let d = (side * 0.3125).clamp(8., 14.);
    let outer = d + 4.;
    let offset = side - outer + 2.;
    let ink = presence_color(look, status);
    let dot = el().size(d, d).radius(d / 2.).fill(ink).center();
    let mark = match status {
        Presence::Online => dot,
        Presence::Idle => dot.key("presence/idle").child(
            el().absolute(-d * 0.08, -d * 0.08)
                .size(d * 0.76, d * 0.76)
                .radius(d / 2.)
                .fill(ring),
        ),
        Presence::DoNotDisturb => dot
            .key("presence/dnd")
            .child(el().size(d * 0.66, d * 0.2).radius(d * 0.1).fill(ring)),
        Presence::Offline => dot
            .key("presence/offline")
            .child(el().size(d * 0.5, d * 0.5).radius(d * 0.25).fill(ring)),
        Presence::Mobile => {
            let phone = col()
                .key("presence/mobile")
                .size(d, d * 1.5)
                .radius(2.)
                .fill(ink)
                .items_center()
                .pt(d * 0.15)
                .gap(d * 0.1)
                .child(el().size(d * 0.7, d * 0.9).radius(1.).fill(ring))
                .child(el().size(d * 0.2, d * 0.2).radius(d * 0.1).fill(ring));
            return face.child(
                el().size(outer, d * 1.5 + 4.)
                    .absolute(offset, offset - d * 0.5)
                    .radius(4.)
                    .fill(ring)
                    .center()
                    .child(phone),
            );
        }
    };
    face.child(
        el().size(outer, outer)
            .absolute(offset, offset)
            .radius(outer / 2.)
            .fill(ring)
            .center()
            .child(mark),
    )
}

/// The red pill with a count of mentions.
pub fn count_pill(look: &Look, count: u64) -> El {
    let shown = if count > 99 {
        "99+".to_owned()
    } else {
        count.to_string()
    };
    el().h(16.0)
        .min_w(16.0)
        .px(4.0)
        .radius(8.0)
        .fill(look.danger)
        .center()
        .child(text(shown).font(type_::SMALL).color(look.on_danger))
}

pub fn group_avatar(
    w: &Window,
    avatars: &[icebreak_model::chat::GroupAvatar; 2],
    side: f32,
    ring: Color,
) -> El {
    let sub = (side * 0.7).round();
    let offset = side - sub;
    let first = w
        .icon(Some(&avatars[0].avatar), sub, sub / 2.0)
        .unwrap_or_else(|| initials(&w.look, &avatars[0].name, sub));
    let second = w
        .icon(Some(&avatars[1].avatar), sub, sub / 2.0)
        .unwrap_or_else(|| initials(&w.look, &avatars[1].name, sub));
    el().size(side, side).child(first).child(
        el().absolute(offset, offset)
            .size(sub, sub)
            .radius(sub / 2.0)
            .fill(ring)
            .padding(1.0)
            .child(second.size(sub - 2.0, sub - 2.0).radius((sub - 2.0) / 2.0)),
    )
}

/// Rows still to come, as a circle and a bar each: the shape of a list while
/// what's in it isn't known yet.
pub fn rows_to_come(look: &Look, count: usize, face: f32, height: f32) -> El {
    const WIDTHS: [f32; 5] = [0.62, 0.45, 0.7, 0.52, 0.38];
    let ink = look.text.alpha(0.07);
    let rows = (0..count).map(|at| {
        // Fainter down the list, which has no known end.
        let faint = 1.0 - at as f32 / count.max(1) as f32;
        row()
            .w_full()
            .h(height)
            .px(8.0)
            .gap(12.0)
            .items_center()
            .opacity(faint)
            .child(el().size(face, face).radius(face / 2.0).fill(ink))
            .child(
                el().w_frac(WIDTHS[at % WIDTHS.len()])
                    .h(14.0)
                    .radius(7.0)
                    .fill(ink),
            )
    });
    col().key("rows-to-come").w_full().children(rows)
}

/// A panel beside the chat, with a line at its edge: some themes draw both in
/// one colour. A phone's panel takes the page.
pub fn beside(w: &Window, panel: El) -> El {
    if w.compact() {
        return panel;
    }
    motion::side_panel(
        row()
            .h_full()
            .min_h(0.0)
            .child(el().w(1.0).h_full().fill(w.look.line))
            .child(panel),
    )
}

/// A dialog's field, ready to type in as the dialog opens. A phone waits for
/// a tap, as its keyboard would cover half the dialog. The dialog has to be
/// an `El::modal`.
pub fn typed_first(w: &Window, field: El) -> El {
    if w.compact() {
        field
    } else {
        field.autofocus()
    }
}

/// The card of a dialog, for its content to be added to: a centred box of
/// `width` by `height` on the desktop, and in the compact layout a page, the
/// whole window under the safe area (docs/client/rune.md, "Compact layout").
/// The caller adds its `gap` and children, and puts the card over its own
/// backdrop as before.
pub fn modal_card(w: &Window, key: &str, width: f32, height: f32) -> El {
    let card = modal_card_fitting(w, key, width, height);
    if w.mobile.layout().compact {
        card
    } else {
        card.h(height)
    }
}

/// The part of a [`modal_card_fitting`] that scrolls, once `content` is
/// taller than `most`; on a phone it takes the page's room.
pub fn fitting_body(w: &Window, content: El, most: f32) -> El {
    let body = col()
        .w_full()
        .scroll(rune::ScrollSpec::default())
        .child(content);
    if w.mobile.layout().compact {
        body.grow(1.0).min_h(0.0)
    } else {
        body.max_h(most)
    }
}

/// A [`modal_card`] as tall as its content, up to `most`: for a form, where a
/// fixed height leaves a gap. What scrolls in it is a [`fitting_body`].
pub fn modal_card_fitting(w: &Window, key: &str, width: f32, most: f32) -> El {
    let card = col().key(key.to_owned()).fill(w.look.sidebar);
    let layout = w.mobile.layout();
    if layout.compact {
        let [top, right, bottom, left] = layout.inset;
        card.w_full()
            .h_full()
            .pt(top + 16.0)
            .pr(right + 16.0)
            .pb(bottom + 16.0)
            .pl(left + 16.0)
    } else {
        card.w(width)
            .max_h(most)
            .padding(16.0)
            .radius(12.0)
            .border(1.0, w.look.line)
    }
}
