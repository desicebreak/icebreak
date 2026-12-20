//! `--default-theme` and `--theme-dev FOLDER`, which only this run has.
//!
//! `--default-theme` starts in the default look and keeps the theme chosen
//! (Back in Settings returns to it): a way back from a theme that makes the
//! window hard to use. `--theme-dev FOLDER` shows a theme maker's folder over
//! the theme chosen and shows it again each time a file in it is saved,
//! checked as an install checks it: a folder that fails the checks is
//! reported once per save and the look before stays. Ctrl+Shift+T turns the
//! theme off, the folder's too, for the rest of the run.

pub use icebreak_rune_kit::ui::theme_run::EVERY;
pub use icebreak_rune_kit::ui::theme_run::Run;

#[cfg(test)]
mod tests {
    use std::{
        path::Path,
        time::{Duration, Instant},
    };

    use super::*;

    use icebreak_themes::themes::scaffold::{self, NewTheme, Start};

    /// A new theme with `accent` over Bonfire.
    fn new_theme(accent: &str) -> NewTheme {
        NewTheme {
            name: "Dev".into(),
            id: Some("com.example.dev".into()),
            author: "me".into(),
            light: false,
            start: Some(Start {
                from: "Bonfire".into(),
                base: "bonfire".into(),
                dark: true,
                colours: serde_json::from_value(
                    serde_json::json!({ "accent": accent, "on-accent": "#000000" }),
                )
                .unwrap(),
            }),
        }
    }

    /// A theme's folder, made from the template.
    fn folder(accent: &str) -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        scaffold::create(folder.path(), &new_theme(accent)).unwrap();
        folder
    }

    /// A save of `theme.toml` with another accent.
    fn write(folder: &Path, accent: &str) {
        let text = scaffold::manifest(&new_theme(accent)).unwrap();
        std::fs::write(folder.join("theme.toml"), text).unwrap();
    }

    #[test]
    fn the_folder_is_shown_and_shown_again_when_a_file_in_it_is_saved() {
        let dir = folder("#ffff00");
        let mut run = Run::new(false, Some(dir.path().to_owned()));
        assert!(run.watching());
        let first = run.start().expect("a passing theme is shown");
        assert_eq!(first.accent.red(), 0xff);

        let now = Instant::now();
        assert!(run.saved(now + EVERY * 2).is_none(), "nothing was saved");

        // A save a moment later, as the file system times it.
        std::thread::sleep(Duration::from_millis(20));
        write(dir.path(), "#00ffff");
        assert!(run.saved(now + EVERY).is_none(), "too soon to look again");
        let second = run.saved(now + EVERY * 4).expect("the save is shown");
        assert_eq!(second.accent.blue(), 0xff);
    }

    #[test]
    fn a_failing_folder_is_read_once_per_save_and_leaves_the_look() {
        let dir = folder("#ffff00");
        let mut run = Run::new(false, Some(dir.path().to_owned()));
        assert!(run.start().is_some());
        std::thread::sleep(Duration::from_millis(20));
        std::fs::write(dir.path().join("theme.toml"), "not toml = [").unwrap();
        let now = Instant::now();
        assert!(run.saved(now + EVERY * 2).is_none(), "it fails its checks");
        assert!(run.saved(now + EVERY * 4).is_none(), "and isn't read again");
        assert!(run.watching(), "but is still watched");
        // Saved right again, it shows.
        std::thread::sleep(Duration::from_millis(20));
        write(dir.path(), "#00ff00");
        assert!(run.saved(now + EVERY * 6).is_some());
    }

    #[test]
    fn turning_the_theme_off_stops_watching_for_the_run() {
        let dir = folder("#ffff00");
        let mut run = Run::new(true, Some(dir.path().to_owned()));
        assert!(run.default_theme);
        run.turn_off();
        assert!(!run.watching());
        assert!(run.start().is_none());
        assert!(run.saved(Instant::now() + EVERY * 9).is_none());
    }

    #[test]
    fn no_folder_is_nothing_to_watch() {
        let mut run = Run::new(true, None);
        assert!(!run.watching());
        assert!(run.start().is_none());
    }
}
