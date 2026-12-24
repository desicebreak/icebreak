//! The picture viewer's zoom, as Discord's client has it: Zoom In grows the
//! picture to 2.5 times its fitted size, about the point clicked (or its
//! middle from the button); a drag or the wheel moves it about, kept over the
//! room it shows in; a click without a drag, or the button again, fits it
//! back. Stepping to another picture fits it too. A click beside the picture
//! closes the viewer.
//!
//! A finger zooms by pinching, up to four times, or by a double tap, and a
//! single tap on it does nothing. With the picture fitted it pulls the picture
//! sideways, and let go far or fast enough steps to the next one.
//!
//! The picture is drawn at `El::scale` and `El::offset`, which Rune springs
//! (and lands at once under Reduce Motion), inside a room that clips it.

use icebreak_app_state::Action;
use rune::{Cursor, Drag, El, MagnifyEvent, Phase, Spring, Tx, WheelEvent};

pub use icebreak_rune_kit::ui::viewer_zoom::Drawn;
use icebreak_rune_kit::window::Window;

/// How large a zoomed picture is, as Discord's media viewer zooms.
pub const SCALE: f32 = 2.5;
/// The most a pinch grows a picture.
const MOST: f32 = 4.0;
/// A press let go within this far of where it went down is a click.
const CLICK_SLOP: f32 = 20.0;
/// A finger this far sideways is pulling the picture to its neighbour.
const PULL_SLOP: f32 = 8.0;
/// Let go past this share of the room, the pull steps.
const PULL_COMMIT: f32 = 0.25;
/// So does a flick this fast, in points a second.
const FLICK: f32 = 500.0;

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

    /// `offset` held so the picture at `scale` covers the room, on each side
    /// it is larger than it.
    fn kept(self, offset: [f32; 2], scale: f32) -> [f32; 2] {
        let fitted = self.fitted();
        let side = |i: usize| {
            let grown = fitted[i] * scale;
            let most = ((grown - grown.min(self.room[i])) / 2.0).max(0.0);
            offset[i].clamp(-most, most)
        };
        [side(0), side(1)]
    }

    /// Where a picture drawn at `offset` moves to as it grows `by` times,
    /// with the point `at` from the room's middle staying under the finger.
    fn about(self, offset: [f32; 2], at: [f32; 2], by: f32) -> [f32; 2] {
        [0, 1].map(|i| at[i] + (offset[i] - at[i]) * by)
    }

    /// Whether `at`, from the room's middle, is on the picture drawn at
    /// `scale` and `offset`.
    fn holds(self, at: [f32; 2], scale: f32, offset: [f32; 2]) -> bool {
        let fitted = self.fitted();
        [0, 1]
            .into_iter()
            .all(|i| (at[i] - offset[i]).abs() <= fitted[i] * scale / 2.0)
    }
}

/// `picture`, drawn at its zoom.
pub fn draw(picture: El, drawn: Drawn) -> El {
    if drawn.zoomed() {
        picture
            .cursor(Cursor::ZoomOut)
            .scale(drawn.scale)
            .offset(drawn.offset[0], drawn.offset[1])
    } else {
        picture.cursor(Cursor::ZoomIn)
    }
}

/// The room the picture shows in, taking the clicks, drags, pinches and
/// wheel that zoom and move it. It clips what grows past it.
pub fn room(w: &Window, content: El) -> El {
    let slide = &w.areas.messages.zoom.slide;
    let slide = if w.motion_reduced() {
        slide.into()
    } else {
        slide.smooth(Spring::from_response(0.25, 1.0))
    };
    rune::el()
        .key("viewer/room")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .center()
        .clip_soft(0.0)
        .child(
            rune::el()
                .key("viewer/slide")
                .w_full()
                .h_full()
                .center()
                .live_offset(slide)
                .child(content),
        )
        .on_drag(|w: &mut Window, drag: &mut Drag, tx: &mut Tx| w.viewer_drag(&*drag, tx))
        .on_magnify(|w: &mut Window, event: MagnifyEvent, _: &mut Tx| w.viewer_pinch(&event))
        .on_wheel(|w: &mut Window, event: WheelEvent, _: &mut Tx| w.viewer_wheel(&event))
        .on_layout(|w: &mut Window, [_, _, width, height]: [f32; 4]| {
            w.areas.messages.zoom.room = [width, height];
        })
}

pub trait WindowViewerZoom {
    /// The shown picture's place and natural size.
    fn viewer_picture(&self) -> Option<(String, usize, [f32; 2])>;
    /// The bar's toggle: in about the picture's middle, or out.
    fn viewer_toggle(&mut self);
    fn viewer_drag(&mut self, drag: &Drag, tx: &mut Tx);
    /// A pinch zooms about the point between the fingers.
    fn viewer_pinch(&mut self, event: &MagnifyEvent) -> bool;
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
        zoom.scale = if zoom.zoomed() { 1.0 } else { SCALE };
        zoom.offset = [0.0; 2];
    }

    fn viewer_drag(&mut self, drag: &Drag, tx: &mut Tx) {
        let still = drag.dx.hypot(drag.dy) < CLICK_SLOP;
        let clicked = still && drag.phase == Phase::Up && !drag.cancelled();
        let Some((item, index, natural)) = self.viewer_picture() else {
            // Nothing has come to click on.
            if clicked {
                self.dispatch(Action::CloseImage);
            }
            return;
        };
        let fit = Fit {
            natural,
            room: [drag.w, drag.h],
        };
        let steps = self.client.state().viewer.as_ref().is_some_and(|viewer| {
            let messages = &self.client.state().messages;
            messages
                .iter()
                .find(|m| m.item == viewer.item)
                .is_some_and(|m| m.attachments.iter().filter(|a| a.image).count() > 1)
        });
        let reduced = self.motion_reduced();
        let zoom = &mut self.areas.messages.zoom;
        zoom.take(&item, index);
        match drag.phase {
            Phase::Down => {
                zoom.last = [0.0; 2];
                zoom.sliding = false;
            }
            Phase::Move => {
                let by = [drag.dx - zoom.last[0], drag.dy - zoom.last[1]];
                zoom.last = [drag.dx, drag.dy];
                if zoom.zoomed() {
                    let offset = [zoom.offset[0] + by[0], zoom.offset[1] + by[1]];
                    zoom.offset = fit.kept(offset, zoom.scale);
                } else if drag.touch()
                    && steps
                    && (zoom.sliding
                        || (drag.dx.abs() > PULL_SLOP && drag.dx.abs() > drag.dy.abs()))
                {
                    zoom.sliding = true;
                    zoom.slide.snap([drag.dx, 0.0]);
                    tx.live_only();
                } else {
                    tx.live_only();
                }
            }
            Phase::Up if zoom.sliding => {
                zoom.sliding = false;
                let speed = drag.velocity()[0] * drag.dx.signum();
                let through =
                    !drag.cancelled() && (drag.dx.abs() > drag.w * PULL_COMMIT || speed > FLICK);
                if through {
                    zoom.slide.snap([0.0, 0.0]);
                    let by = if drag.dx < 0.0 { 1 } else { -1 };
                    self.dispatch(Action::StepImage(by));
                } else if reduced {
                    zoom.slide.snap([0.0, 0.0]);
                } else {
                    zoom.slide.set([0.0, 0.0]);
                }
            }
            Phase::Up if !clicked => {}
            Phase::Up => {
                let at = [drag.x - drag.w / 2.0, drag.y - drag.h / 2.0];
                if !fit.holds(at, zoom.scale, zoom.offset) {
                    self.dispatch(Action::CloseImage);
                    return;
                }
                // A finger's single tap leaves the picture be.
                if drag.touch() && drag.clicks != 2 {
                    return;
                }
                if zoom.zoomed() {
                    zoom.scale = 1.0;
                    zoom.offset = [0.0; 2];
                } else {
                    zoom.scale = SCALE;
                    zoom.offset = fit.kept(fit.about([0.0; 2], at, SCALE), SCALE);
                }
            }
        }
    }

    fn viewer_pinch(&mut self, event: &MagnifyEvent) -> bool {
        let Some((item, index, natural)) = self.viewer_picture() else {
            return false;
        };
        let zoom = &mut self.areas.messages.zoom;
        zoom.take(&item, index);
        let fit = Fit {
            natural,
            room: zoom.room,
        };
        let scale = (zoom.scale * (1.0 + event.delta)).clamp(1.0, MOST);
        let at = [event.x - zoom.room[0] / 2.0, event.y - zoom.room[1] / 2.0];
        let offset = fit.about(zoom.offset, at, scale / zoom.scale);
        zoom.offset = fit.kept(offset, scale);
        zoom.scale = scale;
        true
    }

    fn viewer_wheel(&mut self, event: &WheelEvent) -> bool {
        let Some((item, index, natural)) = self.viewer_picture() else {
            return false;
        };
        let zoom = &mut self.areas.messages.zoom;
        if !zoom.is_for(&item, index) || !zoom.zoomed() {
            return false;
        }
        let fit = Fit {
            natural,
            room: zoom.room,
        };
        let offset = [zoom.offset[0] + event.dx, zoom.offset[1] + event.dy];
        zoom.offset = fit.kept(offset, zoom.scale);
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
        assert_eq!(fit.kept([500.0, -500.0], SCALE), [100.0, -75.0]);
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

    #[test]
    fn a_pinch_keeps_the_point_between_the_fingers_still() {
        let fit = Fit {
            natural: [800.0, 600.0],
            room: [800.0, 600.0],
        };
        // The point 100 right of the middle is the picture's point at 100;
        // twice the size, the picture's middle is 100 to the left.
        assert_eq!(fit.about([0.0; 2], [100.0, 0.0], 2.0), [-100.0, 0.0]);
        // Pinched back, it is where it began.
        assert_eq!(fit.about([-100.0, 0.0], [100.0, 0.0], 0.5), [0.0; 2]);
    }
}
