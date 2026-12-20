//! The picture viewer's zoom, as Discord's client has it: Zoom In grows the
//! picture to 2.5 times its fitted size, about the point clicked (or its
//! middle from the button); a drag or the wheel moves it about, kept over the
//! room it shows in; a click without a drag, or the button again, fits it
//! back. Stepping to another picture fits it too.
//!
//! The picture is drawn at `El::scale` and `El::offset`, which Rune springs
//! (and lands at once under Reduce Motion), inside a room that clips it.

use rune::{Cursor, Drag, El, Phase, Tx, WheelEvent};

pub use icebreak_rune_kit::ui::viewer_zoom::Drawn;
use icebreak_rune_kit::window::Window;

/// How large a zoomed picture is, as Discord's media viewer zooms.
pub const SCALE: f32 = 2.5;
/// A press let go within this far of where it went down is a click.
const CLICK_SLOP: f32 = 20.0;

/// The picture's natural size, and the room (the size its box is drawn in).
#[derive(Clone, Copy)]
struct Fit {
    natural: [f32; 2],
    room: [f32; 2],
}

impl Fit {
    /// The natural size shrunk to fit the room, never past 1:1.
    fn fitted(self) -> [f32; 2] {
        let scale = (self.room[0] / self.natural[0].max(1.0))
            .min(self.room[1] / self.natural[1].max(1.0))
            .min(1.0);
        [self.natural[0] * scale, self.natural[1] * scale]
    }

    /// `offset` held so the zoomed picture covers the room, on each side it
    /// is larger than it.
    fn kept(self, offset: [f32; 2]) -> [f32; 2] {
        let fitted = self.fitted();
        let side = |i: usize| {
            let grown = fitted[i] * SCALE;
            let most = ((grown - grown.min(self.room[i])) / 2.0).max(0.0);
            offset[i].clamp(-most, most)
        };
        [side(0), side(1)]
    }
}

/// `picture`, drawn at its zoom.
pub fn draw(picture: El, drawn: Drawn) -> El {
    if drawn.zoomed {
        picture
            .scale(SCALE)
            .offset(drawn.offset[0], drawn.offset[1])
    } else {
        picture
    }
}

/// The room the picture shows in, taking the clicks, drags and wheel that
/// zoom and move it. It clips what grows past it.
pub fn room(drawn: Drawn, content: El) -> El {
    rune::el()
        .key("viewer/room")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .clip_soft(0.0)
        .cursor(if drawn.zoomed {
            Cursor::ZoomOut
        } else {
            Cursor::ZoomIn
        })
        .child(content)
        .on_drag(|w: &mut Window, drag: &mut Drag, _: &mut Tx| w.viewer_drag(&*drag))
        .on_wheel(|w: &mut Window, event: WheelEvent, _: &mut Tx| w.viewer_wheel(&event))
        .on_layout(|w: &mut Window, [_, _, width, height]: [f32; 4]| {
            w.areas.messages.zoom.room = [width, height];
        })
}

pub(crate) trait WindowViewerZoom {
    /// The shown picture's place and natural size.
    fn viewer_picture(&self) -> Option<(String, usize, [f32; 2])>;
    /// The bar's toggle: in about the picture's middle, or out.
    fn viewer_toggle(&mut self);
    fn viewer_drag(&mut self, drag: &Drag);
    /// The wheel moves a zoomed picture about; a picture that fits takes none.
    fn viewer_wheel(&mut self, event: &WheelEvent) -> bool;
}

impl WindowViewerZoom for Window {
    fn viewer_picture(&self) -> Option<(String, usize, [f32; 2])> {
        let viewer = self.client.state().viewer.as_ref()?;
        let state = self.client.state();
        let picture = match viewer.pictures.get(&viewer.index) {
            Some(Some(Ok(picture))) => Some(picture.clone()),
            _ => None,
        }
        .or_else(|| {
            let message = state.messages.iter().find(|m| m.item == viewer.item)?;
            let file = message.attachments.get(viewer.index)?;
            file.preview.clone()
        })?;
        Some((
            viewer.item.clone(),
            viewer.index,
            [picture.width as f32, picture.height as f32],
        ))
    }

    fn viewer_toggle(&mut self) {
        let Some((item, index, _)) = self.viewer_picture() else {
            return;
        };
        let zoom = &mut self.areas.messages.zoom;
        zoom.take(&item, index);
        zoom.zoomed = !zoom.zoomed;
        zoom.offset = [0.0; 2];
    }

    fn viewer_drag(&mut self, drag: &Drag) {
        let Some((item, index, natural)) = self.viewer_picture() else {
            return;
        };
        let fit = Fit {
            natural,
            room: [drag.w, drag.h],
        };
        let zoom = &mut self.areas.messages.zoom;
        zoom.take(&item, index);
        match drag.phase {
            Phase::Down => zoom.last = [0.0; 2],
            Phase::Move => {
                let by = [drag.dx - zoom.last[0], drag.dy - zoom.last[1]];
                zoom.last = [drag.dx, drag.dy];
                if zoom.zoomed {
                    zoom.offset = fit.kept([zoom.offset[0] + by[0], zoom.offset[1] + by[1]]);
                }
            }
            Phase::Up if drag.cancelled => {}
            Phase::Up if zoom.zoomed => {
                if drag.dx.hypot(drag.dy) < CLICK_SLOP {
                    zoom.zoomed = false;
                    zoom.offset = [0.0; 2];
                }
            }
            Phase::Up => {
                let middle = [drag.w / 2.0, drag.h / 2.0];
                let fitted = fit.fitted();
                let from_middle = [drag.x - middle[0], drag.y - middle[1]];
                // A click beside the picture does nothing.
                if from_middle[0].abs() <= fitted[0] / 2.0
                    && from_middle[1].abs() <= fitted[1] / 2.0
                {
                    zoom.zoomed = true;
                    zoom.offset = fit.kept([
                        from_middle[0] * -(SCALE - 1.0),
                        from_middle[1] * -(SCALE - 1.0),
                    ]);
                }
            }
        }
    }

    fn viewer_wheel(&mut self, event: &WheelEvent) -> bool {
        let Some((item, index, natural)) = self.viewer_picture() else {
            return false;
        };
        let zoom = &mut self.areas.messages.zoom;
        if !zoom.is_for(&item, index) || !zoom.zoomed {
            return false;
        }
        let fit = Fit {
            natural,
            room: zoom.room,
        };
        zoom.offset = fit.kept([zoom.offset[0] + event.dx, zoom.offset[1] + event.dy]);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_fits_the_room_stays_inside_it_when_zoomed() {
        let fit = Fit {
            natural: [400.0, 300.0],
            room: [800.0, 600.0],
        };
        assert_eq!(fit.fitted(), [400.0, 300.0]);
        // 1000 × 750 against 800 × 600: 100 more on each side to move over.
        assert_eq!(fit.kept([500.0, -500.0]), [100.0, -75.0]);
    }

    #[test]
    fn a_large_picture_is_fitted_and_not_enlarged() {
        let fit = Fit {
            natural: [1600.0, 600.0],
            room: [800.0, 600.0],
        };
        assert_eq!(fit.fitted(), [800.0, 300.0]);
        let small = Fit {
            natural: [100.0, 100.0],
            room: [800.0, 600.0],
        };
        assert_eq!(small.fitted(), [100.0, 100.0]);
    }
}
