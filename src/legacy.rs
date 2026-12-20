//! keep-yapfast-file
//!
//! The AppImage's own desktop entry and icon, as Yapfast left them before the
//! project was renamed Icebreak: the first start of an AppImage takes them
//! away, so the menu doesn't show one program twice. The autostart entry and
//! the `discord:` link default the old name made are the window's
//! (`crates/icebreak-rune/src/legacy.rs`), and the data folder, the
//! environment and the rest are in `icebreak_core::legacy`. See
//! `docs/legacy.md`; delete this file and its callers to end the compatibility.

use std::path::Path;

/// The app ID of Yapfast's desktop entry and its icon.
const APP_ID: &str = "io.github.yapfast.Yapfast";

/// Takes away the app-menu entry and icon an old AppImage wrote into `data`
/// (`$XDG_DATA_HOME`), if its entry runs `image`: that AppImage is the one
/// Icebreak is now, updated in place, and the entry would show it twice
/// under the old name. One that runs another file is left to that file.
pub fn remove_appimage_entry(data: &Path, image: &str) {
    let entry = data.join("applications").join(format!("{APP_ID}.desktop"));
    let Ok(text) = std::fs::read_to_string(&entry) else {
        return;
    };
    if text
        .lines()
        .any(|line| line.starts_with("Exec=") && line.contains(image))
    {
        let _ = std::fs::remove_file(&entry);
        let icon = data
            .join("icons/hicolor/scalable/apps")
            .join(format!("{APP_ID}.svg"));
        let _ = std::fs::remove_file(icon);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_appimage_entry_goes_when_it_runs_this_appimage() {
        let data = tempfile::tempdir().unwrap();
        let entry = data.path().join(format!("applications/{APP_ID}.desktop"));
        let icon = data
            .path()
            .join(format!("icons/hicolor/scalable/apps/{APP_ID}.svg"));
        for file in [&entry, &icon] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "x").unwrap();
        }
        std::fs::write(
            &entry,
            "[Desktop Entry]\nExec=\"/a/Yapfast.AppImage\" --open-link %u\n",
        )
        .unwrap();
        remove_appimage_entry(data.path(), "/b/Other.AppImage");
        assert!(
            entry.exists() && icon.exists(),
            "another AppImage's entry stays"
        );
        remove_appimage_entry(data.path(), "/a/Yapfast.AppImage");
        assert!(!entry.exists() && !icon.exists());
    }
}
