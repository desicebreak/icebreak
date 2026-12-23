//! The window's UI zoom, as a browser's page zoom: Ctrl with + or - steps
//! through the core's levels (`icebreak_core::zoom`), Ctrl+0 returns to 100%,
//! and Ctrl with the wheel steps as well. The level is Rune's `Cx::zoom`,
//! which lays the view out in a window `1 / level` as many points across and
//! draws it at `level` times the window's scale; it's kept in `layout.toml`
//! as `zoom`, as the iced window kept it.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use icebreak_core::zoom::{self, Step};
use rune::{KeyEvent, Mods};

/// How long the level shows in the note after it changes.
pub const NOTE: Duration = Duration::from_millis(1200);

/// The zoom level and what it needs to keep to the window's room. The view
/// reads it by shared reference, so what the view itself settles is in cells.
pub struct Zoom {
    level: Cell<f32>,
    /// The window's size in points at 100%, as the view last laid it out.
    room: Cell<(f32, f32)>,
    /// A level kept from a larger screen has come down to the room here.
    fitted: Cell<bool>,
    /// The wheel's scrolling not yet worth a step.
    wheel: zoom::Wheel,
    /// Until when the note shows the level.
    noted: Option<Instant>,
}

impl Default for Zoom {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Zoom {
    /// At the level `saved` holds, if it's a known one; else 100%.
    pub fn new(saved: Option<f32>) -> Self {
        Self {
            level: Cell::new(zoom::saved(saved)),
            room: Cell::default(),
            fitted: Cell::default(),
            wheel: zoom::Wheel::default(),
            noted: None,
        }
    }

    pub fn level(&self) -> f32 {
        self.level.get()
    }

    /// The window's size in points at 100%, once the view was laid out.
    pub fn room(&self) -> Option<(f32, f32)> {
        Some(self.room.get()).filter(|room| room.0 > 0.0 && room.1 > 0.0)
    }

    /// Notes the window's size as the view was just laid out (`size` in
    /// its points, which the level shrinks), and brings a level the window
    /// has no room for, kept from a larger screen, down to what its room
    /// allows, once. Never below 100%: a phone is narrower than the smallest
    /// desktop window and has a layout of its own. Not kept: the next start
    /// on the larger screen zooms as before. Returns the level to draw at.
    pub fn settle(&self, size: (f32, f32)) -> f32 {
        let level = self.level.get();
        if size.0 <= 0.0 || size.1 <= 0.0 {
            return level;
        }
        let room = (size.0 * level, size.1 * level);
        self.room.set(room);
        if self.fitted.replace(true) {
            return level;
        }
        let fitted = level.min(zoom::most(room.0 as u32, room.1 as u32, 1.0).max(1.0));
        if fitted < level {
            tracing::info!(level, fitted, "the saved zoom doesn't fit the window");
            self.level.set(fitted);
        }
        self.level.get()
    }

    /// Steps the zoom, no further in than the window's room allows, and has
    /// the note show the level, also when the step couldn't change it, which
    /// says where the zoom stands. The new level, when it changed.
    pub fn step(&mut self, step: Step) -> Option<f32> {
        let level = self.level.get();
        let (width, height) = self.room.get();
        let next = zoom::stepped(level, step, zoom::most(width as u32, height as u32, 1.0));
        self.noted = Some(Instant::now() + NOTE);
        if (next - level).abs() < f32::EPSILON {
            return None;
        }
        self.level.set(next);
        Some(next)
    }

    /// The level to show in the note, while it shows.
    pub fn note(&self) -> Option<f32> {
        self.noted.map(|_| self.level.get())
    }

    /// Takes the note away once its time is up: whether it was shown.
    pub fn expire(&mut self) -> bool {
        if self.noted.is_some_and(|until| Instant::now() >= until) {
            self.noted = None;
            return true;
        }
        false
    }

    /// The step a turn of the wheel with Ctrl held comes to, as a notch or a
    /// touchpad's pixels add up to one: `dy` is positive when the content
    /// moves down, which is the wheel rolled up. `None` without Ctrl, which
    /// also lets go of what the wheel had gathered.
    pub fn wheel(&mut self, dy: f32, precise: bool, mods: Mods) -> Option<Step> {
        if !mods.primary() {
            self.wheel.reset();
            return None;
        }
        if precise {
            self.wheel.pixels(f64::from(dy))
        } else {
            self.wheel.lines(f64::from(dy))
        }
    }
}

/// The narrowest a phone's layout is drawn at, in points, however large its
/// text is set.
const NARROWEST: f32 = 320.0;

/// How much a touch screen's view grows for the system's text size `scale`,
/// in a window `width` points across. It grows the whole view, and no further
/// than leaves the narrowest phone's width to lay out in.
pub fn text_factor(scale: f32, width: f32) -> f32 {
    if !scale.is_finite() || scale <= 0.0 {
        return 1.0;
    }
    scale.clamp(0.85, (width / NARROWEST).max(1.0))
}

/// The step a key asks for: Ctrl (Cmd on macOS) with + or - or 0. Rune sends
/// such a chord as `Key::Command` with the character of the US key in that
/// place, so it is the same on any layout (`+` is Shift on the `=` key, and
/// both step in).
pub fn key_step(event: &KeyEvent) -> Option<Step> {
    if !event.mods.primary() || event.mods.alt {
        return None;
    }
    let rune::Key::Command(key) = event.key else {
        return None;
    };
    zoom::key_step(key.encode_utf8(&mut [0; 4]))
}

#[cfg(test)]
mod tests {
    use rune::Key;

    use super::*;

    fn with(text: &str, mods: Mods) -> KeyEvent {
        KeyEvent {
            key: Key::Command(text.chars().next().unwrap()),
            mods,
        }
    }

    fn ctrl(text: &str) -> KeyEvent {
        with(
            text,
            Mods {
                cmd: true,
                ..Mods::default()
            },
        )
    }

    #[test]
    fn the_systems_text_size_grows_the_view_while_it_has_room() {
        assert_eq!(text_factor(1.0, 411.0), 1.0);
        assert_eq!(text_factor(1.15, 411.0), 1.15);
        assert_eq!(text_factor(2.0, 400.0), 1.25, "320 points stay");
        assert_eq!(text_factor(2.0, 1280.0), 2.0);
        assert_eq!(text_factor(0.85, 411.0), 0.85);
        assert_eq!(text_factor(1.3, 300.0), 1.0, "no room to grow");
    }

    #[test]
    fn ctrl_with_plus_minus_or_zero_steps_the_zoom() {
        assert_eq!(key_step(&ctrl("=")), Some(Step::In));
        assert_eq!(key_step(&ctrl("+")), Some(Step::In));
        assert_eq!(key_step(&ctrl("-")), Some(Step::Out));
        assert_eq!(key_step(&ctrl("0")), Some(Step::Reset));
        assert_eq!(key_step(&ctrl("a")), None);
        let plain = with("=", Mods::default());
        assert_eq!(key_step(&plain), None, "without Ctrl it types");
        let alt = with(
            "=",
            Mods {
                cmd: true,
                alt: true,
                ..Mods::default()
            },
        );
        assert_eq!(key_step(&alt), None, "Ctrl+Alt is AltGr");
    }

    #[test]
    fn steps_stop_where_the_window_has_no_room_and_say_the_level_either_way() {
        let mut zoom = Zoom::default();
        // 1120 x 760 points leave room to zoom in as far as 1.35 (760 / 560).
        assert_eq!(zoom.settle((1120.0, 760.0)), 1.0);
        let mut level = 1.0;
        while let Some(next) = zoom.step(Step::In) {
            assert!(next > level);
            level = next;
            zoom.settle((1120.0 / level, 760.0 / level));
        }
        assert_eq!(level, 1.35);
        assert!(zoom.note().is_some(), "the level shows though it stayed");
        assert_eq!(zoom.step(Step::Reset), Some(1.0));
        assert_eq!(zoom.step(Step::Reset), None);
        assert_eq!(zoom.step(Step::Out), Some(0.95));
    }

    #[test]
    fn a_level_kept_from_a_larger_screen_comes_down_once() {
        let zoom = Zoom::new(Some(2.0));
        // 2.0 on a 1120 x 760 window would lay out in 560 x 380 points.
        // The most it has room for: 760 / 560.
        let fits = 760.0 / 560.0;
        assert_eq!(zoom.settle((560.0, 380.0)), fits);
        assert_eq!(zoom.level(), fits);
        // The window then grows and nothing brings the level back up.
        assert_eq!(zoom.settle((2000.0, 1500.0)), fits);
    }

    #[test]
    fn a_phones_screen_is_drawn_at_100_percent_and_keeps_a_smaller_level() {
        let mut zoom = Zoom::default();
        assert_eq!(zoom.settle((390.0, 844.0)), 1.0);
        assert_eq!(zoom.step(Step::In), None);
        let larger = Zoom::new(Some(1.5));
        assert_eq!(larger.settle((260.0, 562.0)), 1.0);
        let smaller = Zoom::new(Some(0.8));
        assert_eq!(smaller.settle((487.5, 1055.0)), 0.8);
    }

    #[test]
    fn an_unknown_saved_level_is_100_percent_and_an_empty_window_fits_nothing() {
        let zoom = Zoom::new(Some(1.33));
        assert_eq!(zoom.settle((0.0, 0.0)), 1.0);
        assert!(!zoom.fitted.get(), "no size yet, so nothing was fitted");
    }

    #[test]
    fn the_note_shows_until_its_time_is_up() {
        let mut zoom = Zoom::default();
        assert!(!zoom.expire());
        zoom.step(Step::In);
        assert!(zoom.note().is_some());
        assert!(!zoom.expire(), "not yet");
        zoom.noted = Some(Instant::now() - Duration::from_millis(1));
        assert!(zoom.expire());
        assert!(zoom.note().is_none());
    }

    #[test]
    fn the_wheel_zooms_only_with_ctrl_and_a_touchpad_needs_enough_pixels() {
        let mut zoom = Zoom::default();
        let none = Mods::default();
        let ctrl = Mods {
            cmd: true,
            ..Mods::default()
        };
        assert_eq!(zoom.wheel(1.0, false, none), None);
        assert_eq!(zoom.wheel(1.0, false, ctrl), Some(Step::In));
        assert_eq!(zoom.wheel(-1.0, false, ctrl), Some(Step::Out));
        assert_eq!(zoom.wheel(30.0, true, ctrl), None, "half a step");
        assert_eq!(zoom.wheel(35.0, true, ctrl), Some(Step::In));
        assert_eq!(zoom.wheel(30.0, true, ctrl), None);
        assert_eq!(zoom.wheel(30.0, true, none), None, "Ctrl went up");
        assert_eq!(zoom.wheel(30.0, true, ctrl), None, "what gathered is gone");
    }
}
