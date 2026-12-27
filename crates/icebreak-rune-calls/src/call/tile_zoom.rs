//! How close a stream shown large is, as Discord's client zooms a focused
//! stream: the wheel brings it closer about the pointer, a drag moves it
//! about, and the button over it goes between twice as close and fitted.

use icebreak_text::i18n::tr;
use rune::{Cursor, Drag, El, Phase, Tx, WheelEvent, el};

use super::tile_view::glass_icon;
use icebreak_rune_kit::{icons, look::Look, window::Window};

/// How close the button brings a stream.
const CLOSER: f32 = 2.0;
/// The closest the wheel does.
const MOST: f32 = 5.0;
/// How much closer one notch of the wheel is.
const NOTCH: f32 = 1.1;
/// How far a trackpad scrolls for as much, in points.
const NOTCH_POINTS: f32 = 50.0;

/// `at` held so that a picture `zoom` times a tile of `size` covers it.
fn kept(at: [f32; 2], zoom: f32, size: [f32; 2]) -> [f32; 2] {
    [0, 1].map(|side| {
        let most = size[side] * (zoom - 1.0).max(0.0) / 2.0;
        at[side].clamp(-most, most)
    })
}

/// Where a picture at `at` goes as it grows `by` times about `pointer`, both
/// from the tile's middle.
fn about(at: [f32; 2], pointer: [f32; 2], by: f32) -> [f32; 2] {
    [0, 1].map(|side| pointer[side] + (at[side] - pointer[side]) * by)
}

/// `picture`, which fills a tile of `size`, as close as it was brought.
pub(super) fn draw(w: &Window, picture: El, size: [f32; 2]) -> El {
    let calls = &w.areas.calls;
    let closer = calls.zoom > 1.0;
    let picture = if closer {
        let [x, y] = kept(calls.zoom_at, calls.zoom, size);
        picture.scale(calls.zoom).offset(x, y)
    } else {
        picture
    };
    let room = el()
        .key("stage/zoom-room")
        .size(size[0], size[1])
        .child(picture)
        .on_wheel(move |w: &mut Window, event: WheelEvent, _: &mut Tx| wheel(w, &event, size));
    if closer {
        room.cursor(Cursor::Grab)
            .on_drag(move |w: &mut Window, drag: &mut Drag, _: &mut Tx| pull(w, drag, size))
    } else {
        room
    }
}

/// The wheel; Ctrl with it is the window's own zoom.
fn wheel(w: &mut Window, event: &WheelEvent, size: [f32; 2]) -> bool {
    if event.mods.primary() {
        return false;
    }
    let notches = event.ticks.unwrap_or(event.dy / NOTCH_POINTS);
    let calls = &mut w.areas.calls;
    let was = calls.zoom.max(1.0);
    let zoom = (was * NOTCH.powf(notches)).clamp(1.0, MOST);
    let pointer = [event.x - size[0] / 2.0, event.y - size[1] / 2.0];
    calls.zoom_at = kept(about(calls.zoom_at, pointer, zoom / was), zoom, size);
    calls.zoom = zoom;
    true
}

fn pull(w: &mut Window, drag: &Drag, size: [f32; 2]) {
    let calls = &mut w.areas.calls;
    match drag.phase {
        Phase::Down => calls.zoom_pulled = [0.0; 2],
        Phase::Move => {
            let [x, y] = calls.zoom_pulled;
            let at = [
                calls.zoom_at[0] + drag.dx - x,
                calls.zoom_at[1] + drag.dy - y,
            ];
            calls.zoom_pulled = [drag.dx, drag.dy];
            calls.zoom_at = kept(at, calls.zoom, size);
        }
        _ => {}
    }
}

/// The button that brings a stream closer, or fits it again.
pub(super) fn button(w: &Window, look: &Look) -> El {
    let (icon, label) = if w.areas.calls.zoom > 1.0 {
        (&icons::ZOOM_OUT, tr("Zoom out"))
    } else {
        (&icons::ZOOM_IN, tr("Zoom in"))
    };
    w.tapped(glass_icon(look, "stage/zoom".into(), icon, label))
        .on_press(|w: &mut Window| {
            let calls = &mut w.areas.calls;
            let closer = calls.zoom > 1.0;
            calls.fit();
            if !closer {
                calls.zoom = CLOSER;
            }
        })
}

/// The button that has the stage over the whole window, or back.
pub(super) fn full_button(w: &Window, look: &Look, full: bool) -> El {
    let (icon, label) = if full {
        (&icons::MINIMIZE, tr("Exit full screen"))
    } else {
        (&icons::MAXIMIZE, tr("Full screen"))
    };
    w.tapped(glass_icon(look, "stage/full".into(), icon, label))
        .on_press(move |w: &mut Window| w.areas.calls.full = !full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closer_picture_grows_about_the_pointer_and_covers_its_tile() {
        let size = [400.0, 200.0];
        // Twice as close about a point: that point stays where it is.
        assert_eq!(about([0.0, 0.0], [100.0, -50.0], 2.0), [-100.0, 50.0]);
        assert_eq!(about([30.0, 10.0], [30.0, 10.0], 2.0), [30.0, 10.0]);
        assert_eq!(kept([-900.0, 40.0], 2.0, size), [-200.0, 40.0]);
        assert_eq!(kept([50.0, 50.0], 1.0, size), [0.0, 0.0]);
    }
}
