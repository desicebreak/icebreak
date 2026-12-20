//! State the window keeps between frames for `theme_run`.

use icebreak_themes::theme::Theme;
use icebreak_themes::themes::check;
use icebreak_themes::themes::check::Files;
use icebreak_themes::themes::check::Strictness;
use icebreak_themes::themes::options::Choices;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;
use std::time::SystemTime;

/// What this run was started with.
#[derive(Default)]
pub struct Run {
    /// `--default-theme`.
    pub default_theme: bool,
    pub dev: Option<Dev>,
}

/// `--theme-dev`'s folder, and when it last changed as it was last read.
pub struct Dev {
    pub folder: PathBuf,
    /// The newest change in the folder when it was last read, whether that
    /// read passed or not, so a folder that fails is read again only once
    /// it's saved again.
    pub seen: Option<Option<SystemTime>>,
    /// Ctrl+Shift+T turned the folder off for the rest of this run.
    pub off: bool,
    /// When the folder is next looked at.
    pub next: Option<Instant>,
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

/// How often the folder is looked at for a save.
pub const EVERY: Duration = Duration::from_millis(500);

/// Reads and checks the folder; what fails is printed and the look before
/// stays.
pub fn read(dev: &mut Dev) -> Option<Theme> {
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

/// The newest change in a folder, two levels deep.
pub fn newest(folder: &Path) -> Option<SystemTime> {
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

/// The colours the theme in `folder` resolves to, if it passes the checks an
/// install makes.
pub fn theme(folder: &Path) -> Result<Theme, String> {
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
    crate::ui::settings::palette_of(&package, &Choices::default())
        .map(|(theme, _)| theme)
        .map_err(|error| format!("--theme-dev: {}: {error}", folder.display()))
}
