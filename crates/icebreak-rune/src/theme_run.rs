//! `--default-theme` and `--theme-dev FOLDER`, which only this run has.
//!
//! `--default-theme` starts in the default look and keeps the theme chosen
//! (Back in Settings returns to it): a way back from a theme that makes the
//! window hard to use. `--theme-dev FOLDER` shows a theme maker's folder over
//! the theme chosen and shows it again each time a file in it is saved,
//! checked as an install checks it: a folder that fails the checks is
//! reported once per save and the look before stays. Ctrl+Shift+T turns the
//! theme off, the folder's too, for the rest of the run.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use icebreak_themes::{
    theme::Theme,
    themes::{
        check::{self, Files, Strictness},
        options::Choices,
    },
};

/// How often the folder is looked at for a save.
pub const EVERY: Duration = Duration::from_millis(500);

/// What this run was started with.
#[derive(Default)]
pub struct Run {
    /// `--default-theme`.
    pub default_theme: bool,
    dev: Option<Dev>,
}

/// `--theme-dev`'s folder, and when it last changed as it was last read.
struct Dev {
    folder: PathBuf,
    /// The newest change in the folder when it was last read, whether that
    /// read passed or not, so a folder that fails is read again only once
    /// it's saved again.
    seen: Option<Option<SystemTime>>,
    /// Ctrl+Shift+T turned the folder off for the rest of this run.
    off: bool,
    /// When the folder is next looked at.
    next: Option<Instant>,
}

impl Run {
    pub fn new(default_theme: bool, dev_folder: Option<PathBuf>) -> Self {
        Self {
            default_theme,
            dev: dev_folder.map(|folder| Dev {
                folder,
                seen: None,
                off: false,
                next: None,
            }),
        }
    }

    /// Whether a folder is watched: it was given and hasn't been turned off.
    pub fn watching(&self) -> bool {
        self.dev.as_ref().is_some_and(|dev| !dev.off)
    }

    /// The folder's theme as it stands, read once at start.
    pub fn start(&mut self) -> Option<Theme> {
        let dev = self.dev.as_mut().filter(|dev| !dev.off)?;
        read(dev)
    }

    /// The folder's theme again if a file in it changed since it was read
    /// and it still passes its checks, looked at no oftener than [`EVERY`].
    pub fn saved(&mut self, now: Instant) -> Option<Theme> {
        let dev = self.dev.as_mut().filter(|dev| !dev.off)?;
        if dev.next.is_some_and(|next| now < next) {
            return None;
        }
        dev.next = Some(now + EVERY);
        if dev.seen == Some(newest(&dev.folder)) {
            return None;
        }
        read(dev)
    }

    /// Stops showing and watching the folder for the rest of this run.
    pub fn turn_off(&mut self) {
        if let Some(dev) = &mut self.dev {
            dev.off = true;
        }
    }
}

/// Reads and checks the folder; what fails is printed and the look before
/// stays.
fn read(dev: &mut Dev) -> Option<Theme> {
    // Not read again until the next save, whether it passes or not.
    dev.seen = Some(newest(&dev.folder));
    match theme(&dev.folder) {
        Ok(theme) => {
            tracing::info!("--theme-dev: showing {} as saved", dev.folder.display());
            Some(theme)
        }
        Err(reason) => {
            tracing::warn!("{reason}");
            None
        }
    }
}

/// The colours the theme in `folder` resolves to, if it passes the checks an
/// install makes.
fn theme(folder: &Path) -> Result<Theme, String> {
    let files = Files::read(folder)?;
    let report = check::check(&files, Strictness::Install);
    if !report.passed() {
        return Err(format!(
            "--theme-dev: {} doesn't pass its checks, so the look before stays:\n{}",
            folder.display(),
            report.text()
        ));
    }
    let package = report.package.expect("a passed check has its package");
    crate::view::settings::palette_of(&package, &Choices::default())
        .map(|(theme, _)| theme)
        .map_err(|error| format!("--theme-dev: {}: {error}", folder.display()))
}

/// The newest change in a folder, two levels deep.
fn newest(folder: &Path) -> Option<SystemTime> {
    fn walk(folder: &Path, depth: usize, newest: &mut Option<SystemTime>) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if let Ok(modified) = metadata.modified() {
                *newest = (*newest).max(Some(modified));
            }
            if metadata.is_dir() && depth > 0 {
                walk(&entry.path(), depth - 1, newest);
            }
        }
    }
    let mut found = None;
    walk(folder, 2, &mut found);
    found
}

#[cfg(test)]
mod tests {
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
