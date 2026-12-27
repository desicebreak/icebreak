//! How wide the picker is: the composer's, with its tabs, grows as its left
//! edge is dragged, and keeps the width it was given; its tiles fill it.

use icebreak_rune_kit::{ui::picker::PickerTarget, window::Window};
use icebreak_text::i18n::tr;
use rune::{Cursor, Drag, El, Phase, el};

/// Its width till it's dragged, and the least it takes.
pub(crate) const MODAL_W: f32 = 498.0;
/// The setting it's kept in, and the name the iced window first gave it.
const KEPT: [&str; 2] = ["picker_width", "gif_picker_width"];
/// The rail of servers, which it leaves in sight.
const RAIL: f32 = 80.0;
/// How far inside the composer's right end it ends.
pub(super) const INSET: f32 = 24.0;

/// The message box it's over the end of, when it's for one.
pub(super) fn anchor(w: &Window) -> Option<[f32; 4]> {
    if w.compact() {
        return None;
    }
    match w.picker.target {
        PickerTarget::Composer => w.picker.composer_bounds,
        PickerTarget::Aside => w.picker.aside_bounds,
        PickerTarget::React(_) | PickerTarget::Status => None,
    }
}

/// Whether its edge drags: over the composer, where there's room to grow.
fn resizes(w: &Window) -> bool {
    w.picker.target == PickerTarget::Composer
        && !w.compact()
        && w.picker.composer_bounds.is_some()
        && room(w) > MODAL_W
}

/// The widest it may be: its right end stays where it is.
fn room(w: &Window) -> f32 {
    let right = w
        .picker
        .composer_bounds
        .map_or(0.0, |[x, _, width, _]| x + width - INSET);
    (right - RAIL).max(MODAL_W)
}

pub(super) fn panel_width(w: &Window) -> f32 {
    // Across a phone, as the sheet it is there.
    if w.compact() {
        return w.mobile.layout().width;
    }
    let fits = (w.mobile.layout().width - 16.0).max(0.0);
    if !resizes(w) {
        let most = if w.picker.target == PickerTarget::Composer {
            MODAL_W
        } else {
            408.0
        };
        return w.card_width(most).min(fits);
    }
    let wanted = w
        .picker
        .width
        .or_else(|| KEPT.iter().find_map(|key| w.prefs.value::<f32>(key)))
        .filter(|width| width.is_finite())
        .unwrap_or(MODAL_W);
    wanted.clamp(MODAL_W, room(w)).min(fits)
}

/// The width the list has beside its rail and scroll bar.
pub(super) fn list_width(w: &Window) -> f32 {
    (panel_width(w) - 2.0 - 48.0 - 16.0).max(0.0)
}

/// How many tiles at least `least` wide and `gap` apart go in `room`, and how
/// wide each is to fill it.
pub(super) fn tiles(room: f32, least: f32, gap: f32) -> (usize, f32) {
    let count = ((room + gap) / (least + gap)).floor().max(1.0);
    let side = (room - gap * (count - 1.0)) / count;
    (count as usize, side.max(0.0))
}

/// How many tiles `side` wide go in `room` at least `gap` apart, and how far
/// apart to fill it.
pub(super) fn spread(room: f32, side: f32, gap: f32) -> (usize, f32) {
    let count = ((room + gap) / (side + gap)).floor().max(1.0);
    let between = if count > 1.0 {
        (room - side * count) / (count - 1.0)
    } else {
        gap
    };
    (count as usize, between.max(0.0))
}

/// The left edge: dragged, it sets the width, kept once let go; a double
/// click gives the picker its own again.
pub(super) fn edge(w: &Window) -> Option<El> {
    if !resizes(w) {
        return None;
    }
    let width = panel_width(w);
    Some(
        el().key("picker/edge")
            .label(tr("Resize"))
            .absolute(0.0, 0.0)
            .w(7.0)
            .h_full()
            .cursor(Cursor::ResizeEw)
            .hover_group()
            .child(
                el().w(2.0)
                    .h_full()
                    .fill(w.look.accent)
                    .group_opacity(0.0, 1.0),
            )
            .on_drag(move |w: &mut Window, drag: &mut Drag, _| {
                if drag.phase == Phase::Down {
                    drag.data = width;
                }
                if drag.phase != Phase::Up {
                    // A click alone leaves the width as it is.
                    if drag.dx != 0.0 {
                        w.picker.width = Some((drag.data - drag.dx).clamp(MODAL_W, room(w)));
                    }
                    return;
                }
                let dragged = w.picker.width.take();
                if drag.cancelled() {
                    return;
                }
                let kept = if drag.clicks == 2 {
                    Some(MODAL_W)
                } else {
                    dragged
                };
                if let Some(kept) = kept {
                    w.prefs.set_value(KEPT[0], &kept.round());
                }
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_the_width_they_have() {
        // Discord's width: three GIFs or two terms across.
        assert_eq!(tiles(472.0, 152.0, 8.0), (3, 152.0));
        assert_eq!(tiles(472.0, 230.0, 12.0), (2, 230.0));
        for room in [500.0, 640.0, 811.0, 1200.0] {
            let (count, side) = tiles(room, 152.0, 8.0);
            assert!(side >= 152.0);
            let taken = side * count as f32 + 8.0 * (count - 1) as f32;
            assert!((taken - room).abs() < 0.01);
            let (count, gap) = spread(room, 48.0, 0.0);
            assert!((48.0 * count as f32 + gap * (count - 1) as f32 - room).abs() < 0.01);
        }
        assert_eq!(tiles(10.0, 152.0, 8.0), (1, 10.0));
    }
}
