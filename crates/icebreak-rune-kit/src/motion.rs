//! How the window's surfaces arrive and leave (docs/client/motion.md). Each
//! kind has one motion here, so a dialog opens the same way everywhere. What
//! arrives takes the pointer and the keys from its first frame, so none of
//! them holds anyone up, and Rune turns each into a short fade while motion
//! is reduced.

use std::f32::consts::FRAC_PI_2;

use rune::{Align, Color, Edge, El, Side, Spring, SpringPair, Transition, Vec2};

use crate::icons;

/// A small control answering a press: a knob, a chevron, a pill.
pub const CONTROL: Spring = Spring::new(0.22, 0.0);

/// A sound's level on a meter: quick enough to follow a voice, and without
/// the steps it's measured in.
pub const LEVEL: Spring = Spring::new(0.12, 0.0);

/// How far a button gives while it's held, and an icon alone.
pub const PRESSED: f32 = 0.97;
pub const PRESSED_ICON: f32 = 0.9;

/// Menus and cards beside a control, and the layer under any surface: quick, as
/// what was there shows through until it has faded in.
const LIGHT: SpringPair = SpringPair::new(Spring::new(0.15, 0.0), Spring::new(0.12, 0.0));
/// Dialogs, pages and panels.
const SURFACE: SpringPair = SpringPair::new(Spring::new(0.26, 0.0), Spring::new(0.18, 0.0));
/// What a phone pulls up from its foot.
const SHEET: SpringPair = SpringPair::new(Spring::new(0.32, 0.0), Spring::new(0.24, 0.0));
/// Something small that was just added, with a little life in it.
const POP: SpringPair = SpringPair::new(Spring::new(0.25, 0.2), Spring::new(0.14, 0.0));

/// `from` away from its place, fading.
fn drift(x: f32, y: f32) -> Transition {
    Transition::offset(x, y).combined(Transition::opacity())
}

/// The layer a surface stands on, the dimmed window or nothing drawn: it
/// fades in under what's on it, and takes that along as it goes.
pub fn layer(layer: El) -> El {
    layer.transition(Transition::opacity().springs(LIGHT))
}

/// A dialog's card, growing into the middle of its [`layer`].
pub fn dialog(card: El) -> El {
    card.transition(Transition::scale(0.95).springs(SURFACE))
}

/// A card or menu beside a control, on its `side` and lined up with it at
/// `align`: it grows from the corner nearest the control.
pub fn popover(card: El, side: Side, align: Align) -> El {
    let from = nearest(side, align);
    card.transition(Transition::scale_anchor(0.94, from).springs(LIGHT))
}

/// The point of a card, as a share of its size, nearest the control it
/// stands on the `side` of.
fn nearest(side: Side, align: Align) -> Vec2 {
    let along = match align {
        Align::Start => 0.0,
        Align::End => 1.0,
        _ => 0.5,
    };
    match side {
        Side::Top => Vec2::new(along, 1.0),
        Side::Bottom => Vec2::new(along, 0.0),
        Side::Left => Vec2::new(1.0, along),
        Side::Right => Vec2::new(0.0, along),
    }
}

/// A menu at the pointer.
pub fn menu(card: El) -> El {
    popover(card, Side::Right, Align::Start)
}

/// A page taking the whole of a phone's window.
pub fn page(page: El) -> El {
    page.transition(drift(0.0, 40.0).springs(SURFACE))
}

/// A sheet from the window's foot.
pub fn sheet(card: El) -> El {
    card.transition(Transition::move_edge(Edge::Bottom).springs(SHEET))
}

/// A panel beside the conversation. Only where it's drawn moves: the
/// conversation takes its new width at once, as laying its messages out
/// again on every frame would cost.
pub fn side_panel(panel: El) -> El {
    panel.transition(drift(24.0, 0.0).springs(SURFACE))
}

/// What a settings page shows, rising into place. The page it replaces goes
/// at once: two pages of text over each other can't be read.
pub fn section(content: El) -> El {
    let gone = Transition::none();
    let mut change = Transition::asymmetric(drift(0.0, 10.0), gone);
    change.springs = SpringPair::new(SURFACE.enter, gone.springs.exit);
    content.transition(change)
}

/// A bar that comes up from the foot of a page.
pub fn bar(bar: El) -> El {
    bar.transition(drift(0.0, 20.0).springs(SURFACE))
}

/// A notice from the window's right edge.
pub fn toast(card: El) -> El {
    card.transition(drift(48.0, 0.0).springs(SURFACE))
}

/// A card that comes down from the window's top, as a call's ring.
pub fn drop(card: El) -> El {
    card.transition(drift(0.0, -32.0).springs(SURFACE))
}

/// Something small that was just added, as a reaction or a tick.
pub fn pop(small: El) -> El {
    let small_scale = Transition::scale(0.6).allow_small_scale();
    small.transition(small_scale.springs(POP))
}

/// The chevron of what folds: down while it's `open`, right while it's shut,
/// turning between the two.
pub fn chevron(open: bool, size: f32, ink: Color) -> El {
    icons::draw(&icons::CHEVRON_DOWN, size, ink)
        .icon_rotation(if open { 0.0 } else { -FRAC_PI_2 })
        .motion(CONTROL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_popover_grows_from_the_control_it_stands_beside() {
        assert_eq!(nearest(Side::Top, Align::Start), Vec2::new(0.0, 1.0));
        assert_eq!(nearest(Side::Bottom, Align::End), Vec2::new(1.0, 0.0));
        assert_eq!(nearest(Side::Right, Align::Start), Vec2::new(0.0, 0.0));
    }

    #[test]
    fn a_surface_leaves_faster_than_it_arrives() {
        for pair in [LIGHT, SURFACE, SHEET, POP] {
            assert!(pair.exit.duration < pair.enter.duration);
        }
    }
}
