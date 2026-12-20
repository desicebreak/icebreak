//! What the window applies from `layout.json`, read as the settings stand:
//! the text size in chat, the scroll speed, the font files and smoothing,
//! and how animated pictures play. They are read when `layout.json`'s
//! revision moves (`crate::applied`), never each frame, and the keys are the
//! iced window's, so both read the same file.

use rune::FontSmoothing;

use super::Prefs;

/// Discord's text sizes in chat, from 12 px to 24 px.
pub(crate) const TEXT_SIZES: [u8; 7] = [12, 14, 15, 16, 18, 20, 24];
pub(crate) const DEFAULT_TEXT_SIZE: u8 = 15;
/// The scroll speeds offered, in percent.
pub(crate) const SCROLL_SPEEDS: [u16; 7] = [25, 50, 100, 150, 200, 250, 300];
/// Space Between Message Groups' marks, in pixels.
pub(crate) const GROUP_SPACINGS: [u8; 5] = [0, 4, 8, 16, 24];

/// When animated pictures play, as `animate` keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Animate {
    /// While the window has the focus.
    #[default]
    Focused,
    Always,
    Never,
    /// Only the one the pointer is on, which Rune's pictures don't take yet,
    /// so they keep still.
    Hover,
}

impl Prefs {
    /// Messages' text size in pixels: the one chosen, at the nearest size
    /// offered, or what older versions' three sizes were (14, 15 and 18).
    pub fn chat_text_px(&self) -> u8 {
        match (
            self.get::<u8>("chat_text_size"),
            self.get::<i32>("text_size"),
        ) {
            (Some(px), _) => TEXT_SIZES
                .iter()
                .copied()
                .min_by_key(|size| size.abs_diff(px))
                .unwrap_or(DEFAULT_TEXT_SIZE),
            (None, Some(0)) => 14,
            (None, Some(2)) => 18,
            (None, _) => DEFAULT_TEXT_SIZE,
        }
    }

    /// How fast the wheel scrolls, in percent of the desktop's own.
    pub fn scroll_speed(&self) -> u16 {
        self.get::<u16>("scroll_speed")
            .filter(|speed| SCROLL_SPEEDS.contains(speed))
            .unwrap_or(100)
    }

    /// The space between message groups chosen, one of Discord's marks;
    /// unset, the display's own: 16 px in Default, none in Compact.
    pub fn group_spacing(&self) -> u8 {
        self.get::<u8>("message_group_spacing")
            .filter(|spacing| GROUP_SPACINGS.contains(spacing))
            .unwrap_or(if self.message_display_compact { 0 } else { 16 })
    }

    /// The font files the window is drawn in, as chosen, in order.
    pub fn font_files(&self) -> Vec<String> {
        self.get("ui_font_files").unwrap_or_default()
    }

    /// How glyphs are smoothed, in the modes Rune has: it can't draw text
    /// with no antialiasing, so None is the crisp, hinted, whole-pixel mode.
    /// An older layout's `font_antialiasing: false` is None as well.
    pub fn font_smoothing(&self) -> FontSmoothing {
        match self.get::<String>("font_smoothing").as_deref() {
            Some("none") => FontSmoothing::Hinted,
            Some("subpixel") => FontSmoothing::WindfoilRgb,
            Some(_) => FontSmoothing::WindfoilChromium,
            None if self.get::<bool>("font_antialiasing") == Some(false) => FontSmoothing::Hinted,
            None => FontSmoothing::WindfoilChromium,
        }
    }

    /// When animated pictures play.
    pub fn animate(&self) -> Animate {
        match self.get::<String>("animate").as_deref() {
            Some("always") => Animate::Always,
            Some("never") => Animate::Never,
            Some("hover") => Animate::Hover,
            _ => Animate::Focused,
        }
    }

    /// The changes kept since the window started; it moves on each.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Takes in what a change to the file leaves stale in a field read off
    /// it at the start.
    pub fn refresh(&mut self) {
        self.see_through = crate::see_through::SeeThrough::read(&self.raw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(json: &str) -> Prefs {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(icebreak_core::layout_file::LAYOUT), json).unwrap();
        Prefs::load(dir.path())
    }

    #[test]
    fn the_text_size_snaps_and_carries_over_from_older_versions() {
        assert_eq!(with("{}").chat_text_px(), 15);
        assert_eq!(with(r#"{"text_size": 0}"#).chat_text_px(), 14);
        assert_eq!(with(r#"{"text_size": 2}"#).chat_text_px(), 18);
        assert_eq!(
            with(r#"{"text_size": 2, "chat_text_size": 20}"#).chat_text_px(),
            20
        );
        assert_eq!(with(r#"{"chat_text_size": 22}"#).chat_text_px(), 20);
        assert_eq!(with(r#"{"chat_text_size": 1}"#).chat_text_px(), 12);
    }

    #[test]
    fn the_scroll_speed_is_one_of_those_offered() {
        assert_eq!(with("{}").scroll_speed(), 100);
        assert_eq!(with(r#"{"scroll_speed": 200}"#).scroll_speed(), 200);
        assert_eq!(with(r#"{"scroll_speed": 77}"#).scroll_speed(), 100);
    }

    #[test]
    fn smoothing_reads_existing_layouts() {
        assert_eq!(with("{}").font_smoothing(), FontSmoothing::WindfoilChromium);
        assert_eq!(
            with(r#"{"font_antialiasing": false}"#).font_smoothing(),
            FontSmoothing::Hinted
        );
        assert_eq!(
            with(r#"{"font_antialiasing": false, "font_smoothing": "subpixel"}"#).font_smoothing(),
            FontSmoothing::WindfoilRgb
        );
    }

    #[test]
    fn a_kept_change_moves_the_revision_and_the_derived_fields() {
        let mut prefs = with("{}");
        let before = prefs.revision();
        prefs.put(
            "see_through",
            &serde_json::json!({"amount": 50, "look": "blurred"}),
        );
        prefs.refresh();
        assert!(prefs.revision() > before);
        assert_eq!(prefs.see_through.amount, 50);
        assert!(prefs.see_through.blur);
    }
}
