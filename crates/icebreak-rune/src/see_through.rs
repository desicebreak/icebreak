//! The see-through window's backdrop: what the desktop is asked to draw
//! behind a window made transparent (Settings → Appearance → See-through,
//! kept in `layout.json` as `see_through`, as the iced window keeps it).
//! Rune asks the desktop for it, by the protocol each offers: on Wayland
//! `ext-background-effect-v1`, with KDE's `org_kde_kwin_blur` as the older
//! one; on Windows 11 the system backdrop, Acrylic, Mica or Mica Alt. X11
//! is Icebreak's own, KWin's `_KDE_NET_WM_BLUR_BEHIND_REGION` on the window
//! (`native.rs`); where no protocol is offered the window stays solid.
//!
//! The window turns transparent only while the amount is above 0, the look
//! blurs and the GPU draws it (the CPU painter's buffer has no alpha), so
//! the default window is drawn as it always was.

use rune::{Tx, WindowBackdrop};
use serde_json::{Map, Value};

use crate::window::Window;

/// The person's own See-through choices that decide what's asked of the
/// desktop. How much shows through, and the frost over it, are the look's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeeThrough {
    /// How much of the desktop shows through the grounds, in percent.
    pub amount: u8,
    /// The desktop blurs what's behind (a blurred or frosted look).
    pub blur: bool,
    /// The material Windows 11 draws, the one blur choice a system gives.
    material: WindowBackdrop,
}

impl SeeThrough {
    pub fn read(raw: &Map<String, Value>) -> Self {
        let own = raw.get("see_through").and_then(Value::as_object);
        let text = |key: &str| own.and_then(|own| own.get(key)).and_then(Value::as_str);
        Self {
            amount: own
                .and_then(|own| own.get("amount"))
                .and_then(Value::as_u64)
                .map_or(0, |amount| amount.min(100) as u8),
            blur: matches!(text("look"), Some("blurred" | "frosted")),
            material: match text("backdrop") {
                Some("mica") => WindowBackdrop::Mica,
                Some("mica_alt") => WindowBackdrop::MicaAlt,
                _ => WindowBackdrop::Acrylic,
            },
        }
    }

    /// Whether the window is transparent, and what the desktop draws behind
    /// it, with `gpu` drawing the window. Neither on a phone, whose window
    /// fills the screen.
    pub fn wanted(self, gpu: bool) -> (bool, WindowBackdrop) {
        let transparent = self.amount > 0 && gpu && cfg!(desktop);
        let backdrop = match (transparent && self.blur, cfg!(windows)) {
            (false, _) => WindowBackdrop::None,
            (true, true) => self.material,
            (true, false) => WindowBackdrop::Blur,
        };
        (transparent, backdrop)
    }
}

impl Default for SeeThrough {
    fn default() -> Self {
        Self::read(&Map::new())
    }
}

impl Window {
    /// Asks Rune to make the window transparent and the desktop to blur
    /// behind it, or to stop, when See-through says something other than it
    /// last did.
    pub(crate) fn sync_backdrop(&mut self, tx: &mut Tx) {
        let wanted = self.prefs.see_through.wanted(self.gpu);
        if self.around.backdrop == wanted {
            return;
        }
        self.around.backdrop = wanted;
        tx.set_window_transparent(wanted.0);
        tx.set_window_backdrop(wanted.1);
        self.sync_x11_blur();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> SeeThrough {
        let Value::Object(raw) = serde_json::from_str(json).unwrap() else {
            panic!("an object");
        };
        SeeThrough::read(&raw)
    }

    #[test]
    fn a_solid_window_asks_for_nothing() {
        assert_eq!(
            SeeThrough::default().wanted(true),
            (false, WindowBackdrop::None)
        );
        assert_eq!(
            read(r#"{"see_through": {"amount": 0, "look": "blurred"}}"#).wanted(true),
            (false, WindowBackdrop::None)
        );
    }

    #[test]
    fn a_clear_window_is_transparent_without_a_backdrop() {
        let clear = read(r#"{"see_through": {"amount": 40, "look": "clear"}}"#);
        assert_eq!(clear.wanted(true), (true, WindowBackdrop::None));
    }

    #[test]
    fn the_cpu_painter_stays_solid() {
        let blurred = read(r#"{"see_through": {"amount": 40, "look": "frosted"}}"#);
        assert_eq!(blurred.wanted(false), (false, WindowBackdrop::None));
    }

    #[test]
    fn a_blurred_window_asks_the_desktop_by_what_it_has() {
        let blurred =
            read(r#"{"see_through": {"amount": 60, "look": "blurred", "backdrop": "mica_alt"}}"#);
        let (transparent, backdrop) = blurred.wanted(true);
        assert!(transparent);
        assert_eq!(
            backdrop,
            if cfg!(windows) {
                WindowBackdrop::MicaAlt
            } else {
                WindowBackdrop::Blur
            }
        );
    }

    #[test]
    fn the_amount_stops_at_a_hundred() {
        assert_eq!(read(r#"{"see_through": {"amount": 900}}"#).amount, 100);
    }
}
