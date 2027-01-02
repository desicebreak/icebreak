//! The small pieces Members, Invites and Integrations share: a role's chip,
//! as many as fit beside each other, a pill that turns on and off, and
//! cards side by side.

use icebreak_model::chat::ServerRole;
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    motion,
    window::Window,
};
use rune::{El, col, el, row, text};

/// The widest a role's chip gets before its name is cut.
const WIDEST: f32 = 170.0;
const GAP: f32 = 6.0;
/// The room "+12" takes after the chips.
const MORE: f32 = 34.0;

/// About how wide a role's chip is, near enough to choose how many fit.
fn width(name: &str) -> f32 {
    (name.chars().count() as f32 * 7.2 + 32.0).min(WIDEST)
}

fn chip(look: &Look, role: &ServerRole) -> El {
    let dot = role
        .color
        .filter(|color| *color != 0)
        .map_or(look.muted, rgb);
    row()
        .h(24.0)
        .max_w(WIDEST)
        .min_w(0.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .radius(5.0)
        .fill(look.raised)
        .child(el().size(10.0, 10.0).radius(5.0).fill(dot))
        .child(
            text(role.name.clone())
                .font(type_::SMALL)
                .color(look.text)
                .min_w(0.0)
                .truncate(),
        )
}

/// Roles as chips, those that fit in `room` and "+N" for the rest, whose
/// names its tip lists.
pub fn roles(look: &Look, held: &[&ServerRole], room: f32) -> El {
    let mut used = 0.0;
    let mut fit = 0;
    for (at, role) in held.iter().enumerate() {
        let rest = if at + 1 < held.len() { MORE } else { 0.0 };
        used += width(&role.name) + GAP;
        // The first always shows, cut if it must be.
        if at > 0 && used + rest > room {
            break;
        }
        fit = at + 1;
    }
    let mut line = row()
        .w_full()
        .min_w(0.0)
        .gap(GAP)
        .items_center()
        .children(held[..fit].iter().map(|role| chip(look, role)));
    if fit < held.len() {
        let names: Vec<&str> = held[fit..].iter().map(|role| role.name.as_str()).collect();
        line = line.child(
            text(format!("+{}", held.len() - fit))
                .font(type_::SMALL)
                .color(look.secondary)
                .help(names.join(", ")),
        );
    }
    line
}

/// A choice among several shown side by side, filled while it's `on`.
pub fn pill(
    look: &Look,
    key: impl Into<String>,
    label: &str,
    on: bool,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let (ground, ink) = if on {
        (look.accent, look.on_accent)
    } else {
        (look.button(), look.text)
    };
    row()
        .key(key.into())
        .role("checkbox")
        .label(label)
        .focusable(true)
        .h(30.0)
        .max_w(240.0)
        .px(12.0)
        .center()
        .radius(15.0)
        .fill(ground)
        .hover(look.lift(ground))
        .press_scale(motion::PRESSED)
        .child(
            text(label.to_owned())
                .font(type_::SMALL)
                .color(ink)
                .truncate(),
        )
        .on_press(press)
}

/// How many cards at least `least` wide fit side by side in `room`.
pub fn across(room: f32, least: f32, gap: f32) -> usize {
    (((room + gap) / (least + gap)) as usize).max(1)
}

/// Cards in rows of `columns`, each as wide as the others.
pub fn grid(cards: Vec<El>, columns: usize, gap: f32) -> El {
    let mut lines = col().w_full().gap(gap);
    let mut cards = cards.into_iter().peekable();
    while cards.peek().is_some() {
        let mut line = row().w_full().gap(gap).items_start();
        for _ in 0..columns {
            line = line.child(col().grow(1.0).w(0.0).min_w(0.0).children(cards.next()));
        }
        lines = lines.child(line);
    }
    lines
}
