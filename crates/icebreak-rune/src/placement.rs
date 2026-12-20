//! Where the window was left: its place, its size and whether it was
//! maximized, kept in `layout.json` as `placement` (the key, and the shape,
//! the iced window kept it in) and put back at the next start. Rune does the
//! monitor-aware part itself: `App::window_placement` drops a saved position
//! that none of the connected displays shows a grabbable strip of (a monitor
//! unplugged since), keeping the size, and opens maximized if it was. This
//! module turns what Rune reports (`App::on_placement`) into what is kept,
//! and the other way.

use rune::WindowPlacement;
use serde::{Deserialize, Serialize};

/// The window's frame as kept: while it isn't maximized, its size and its
/// top left corner in the desktop's pixels, and whether it was maximized.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
pub struct Placement {
    pub width: u32,
    pub height: u32,
    /// The frame's top left corner. None where the compositor owns the
    /// window's place, as on Wayland.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[i32; 2]>,
    pub maximized: bool,
    /// The scale of the display it was on, where it was saved: Wayland and
    /// macOS give a size in points, which this makes of the pixels. The iced
    /// window kept no scale; its placements count as 1.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
}

fn one() -> f64 {
    1.0
}

fn is_one(scale: &f64) -> bool {
    (*scale - 1.0).abs() < f64::EPSILON
}

/// The least a window is kept at, in pixels: a window dragged down to nothing
/// or a minimized one that reports no size isn't worth coming back to.
const LEAST: u32 = 200;

impl Placement {
    /// What to keep of `seen`, given what was kept `before`: none when
    /// nothing is worth keeping. A maximized window keeps the frame it goes
    /// back to, which Windows says (`restore`), else what was kept before;
    /// a minimized or full screen one keeps what it had.
    pub fn keep(seen: &WindowPlacement, before: Option<Self>) -> Option<Self> {
        if seen.minimized || seen.full_screen {
            return before;
        }
        let scale = if seen.scale > 0.0 && seen.scale.is_finite() {
            seen.scale
        } else {
            1.0
        };
        let (position, (width, height)) = match (seen.maximized, seen.restore) {
            (true, Some((position, size))) => (position, size),
            (true, None) => {
                return before.map(|before| Self {
                    maximized: true,
                    ..before
                });
            }
            (false, _) => (seen.position, seen.content_size),
        };
        if width < LEAST || height < LEAST {
            return before;
        }
        Some(Self {
            width,
            height,
            position: Some([position.0, position.1]),
            maximized: seen.maximized,
            scale,
        })
    }

    /// What Rune opens the window at: this frame, maximized or not.
    pub fn to_rune(self) -> WindowPlacement {
        let position = self.position.map_or((0, 0), |at| (at[0], at[1]));
        WindowPlacement {
            position,
            content_position: position,
            content_size: (self.width, self.height),
            scale: self.scale,
            maximized: self.maximized,
            ..WindowPlacement::default()
        }
    }

    /// A size alone, as a window whose place the compositor owns is known
    /// by: `size` in the window's points, at `scale` pixels to each. A
    /// maximized window's size is the screen's, so what was kept `before`
    /// stays, marked maximized.
    pub fn sized(
        size: (f32, f32),
        scale: f64,
        maximized: bool,
        before: Option<Self>,
    ) -> Option<Self> {
        if maximized {
            return before.map(|before| Self {
                maximized,
                ..before
            });
        }
        let scale = if scale > 0.0 && scale.is_finite() {
            scale
        } else {
            1.0
        };
        let width = (f64::from(size.0) * scale).round() as u32;
        let height = (f64::from(size.1) * scale).round() as u32;
        (width >= LEAST && height >= LEAST).then_some(Self {
            width,
            height,
            position: None,
            maximized,
            scale,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(position: (i32, i32), size: (u32, u32)) -> WindowPlacement {
        WindowPlacement {
            position,
            content_size: size,
            scale: 1.0,
            ..WindowPlacement::default()
        }
    }

    #[test]
    fn a_normal_window_is_kept_as_it_is() {
        let kept = Placement::keep(&seen((40, 30), (1120, 760)), None).unwrap();
        assert_eq!(
            kept,
            Placement {
                width: 1120,
                height: 760,
                position: Some([40, 30]),
                maximized: false,
                scale: 1.0,
            }
        );
        // And Rune opens it there.
        let rune = kept.to_rune();
        assert_eq!((rune.position, rune.content_size), ((40, 30), (1120, 760)));
        assert!(!rune.maximized);
    }

    #[test]
    fn a_monitor_to_the_left_keeps_its_negative_place() {
        let kept = Placement::keep(&seen((-1900, 12), (900, 700)), None).unwrap();
        assert_eq!(kept.position, Some([-1900, 12]));
    }

    #[test]
    fn a_maximized_window_keeps_the_frame_it_goes_back_to() {
        let before = Placement::keep(&seen((40, 30), (1120, 760)), None);
        let mut maximized = seen((0, 0), (1920, 1040));
        maximized.maximized = true;
        // Without the system's own record, what was kept stays and is marked.
        let kept = Placement::keep(&maximized, before).unwrap();
        assert_eq!(
            (kept.width, kept.position, kept.maximized),
            (1120, Some([40, 30]), true)
        );
        // With it (Windows), that frame is kept.
        maximized.restore = Some(((100, 80), (1000, 700)));
        let kept = Placement::keep(&maximized, before).unwrap();
        assert_eq!(
            (kept.width, kept.position, kept.maximized),
            (1000, Some([100, 80]), true)
        );
        // Maximized with nothing kept before: nothing to go back to.
        maximized.restore = None;
        assert_eq!(Placement::keep(&maximized, None), None);
    }

    #[test]
    fn a_minimized_or_full_screen_window_keeps_what_it_had() {
        let before = Placement::keep(&seen((40, 30), (1120, 760)), None);
        let mut minimized = seen((-32000, -32000), (0, 0));
        minimized.minimized = true;
        assert_eq!(Placement::keep(&minimized, before), before);
        let mut full = seen((0, 0), (1920, 1080));
        full.full_screen = true;
        assert_eq!(Placement::keep(&full, before), before);
    }

    #[test]
    fn a_window_with_no_size_is_not_kept() {
        let before = Placement::keep(&seen((40, 30), (1120, 760)), None);
        assert_eq!(Placement::keep(&seen((0, 0), (0, 0)), before), before);
        assert_eq!(Placement::keep(&seen((0, 0), (90, 90)), None), None);
    }

    #[test]
    fn a_placement_the_iced_window_kept_reads_as_it_did() {
        let kept: Placement = serde_json::from_str(
            r#"{"width":1120,"height":760,"position":[10,20],"maximized":true}"#,
        )
        .unwrap();
        assert_eq!(kept.scale, 1.0);
        assert_eq!(kept.position, Some([10, 20]));
        let again = serde_json::to_string(&kept).unwrap();
        assert!(
            !again.contains("scale"),
            "a scale of 1 isn't written: {again}"
        );
        let no_place: Placement =
            serde_json::from_str(r#"{"width":900,"height":600,"maximized":false}"#).unwrap();
        assert_eq!(no_place.position, None);
    }

    #[test]
    fn a_size_alone_is_the_pixels_of_its_points() {
        let kept = Placement::sized((1000.0, 700.0), 1.5, false, None).unwrap();
        assert_eq!((kept.width, kept.height, kept.scale), (1500, 1050, 1.5));
        assert_eq!(kept.position, None);
        assert_eq!(Placement::sized((10.0, 10.0), 1.0, false, None), None);
        assert_eq!(
            Placement::sized((1000.0, 700.0), f64::NAN, false, None)
                .unwrap()
                .width,
            1000
        );
        // Maximized, what was kept stays.
        let kept = Some(kept);
        let maximized = Placement::sized((1920.0, 1080.0), 1.5, true, kept).unwrap();
        assert_eq!((maximized.width, maximized.maximized), (1500, true));
        assert_eq!(Placement::sized((1920.0, 1080.0), 1.5, true, None), None);
    }
}
