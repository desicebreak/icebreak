//! keep-yapfast-file
//!
//! What Yapfast, as the project was called before it was renamed Icebreak,
//! left in the person's own files, which the window takes over on Linux so
//! nothing is doubled or points at a program that is gone: the autostart entry
//! (read as the setting until Icebreak's own replaces it, and removed when the
//! setting is written) and a `discord:` default in `mimeapps.list` that still
//! names the old desktop entry. The data folder, the environment and the rest
//! are in `icebreak_core::legacy`. See `docs/legacy.md`; delete this file and
//! its callers to end the compatibility.

#[cfg(target_os = "linux")]
pub(crate) use linux::*;
#[cfg(not(target_os = "linux"))]
pub(crate) use other::*;

#[cfg(not(target_os = "linux"))]
mod other {
    pub(crate) fn autostart_exists() -> bool {
        false
    }
    pub(crate) fn autostart_name() -> &'static str {
        ""
    }
    pub(crate) fn remove_autostart() {}
    pub(crate) fn retarget_defaults(_current: &str) {}
}

#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};

    /// The app ID of Yapfast's desktop and autostart entries.
    const APP_ID: &str = "io.github.yapfast.Yapfast";

    /// The name Yapfast's autostart entry has in the autostart folder.
    pub(crate) fn autostart_name() -> &'static str {
        APP_ID
    }

    fn autostart_entry(config: &Path) -> PathBuf {
        config.join("autostart").join(format!("{APP_ID}.desktop"))
    }

    fn config() -> Option<PathBuf> {
        Some(directories::BaseDirs::new()?.config_dir().to_owned())
    }

    /// Whether Yapfast's autostart entry is still there.
    pub(crate) fn autostart_exists() -> bool {
        config().is_some_and(|config| autostart_entry(&config).exists())
    }

    /// Takes Yapfast's autostart entry away, as Icebreak's own replaces it.
    pub(crate) fn remove_autostart() {
        if let Some(config) = config() {
            let _ = std::fs::remove_file(autostart_entry(&config));
        }
    }

    /// `mimeapps.list`'s text with Yapfast's desktop entry named as `current`
    /// instead, or nothing when it names none: a person who had Icebreak's
    /// predecessor open `discord:` links still has it do so.
    fn retargeted(text: &str, current: &str) -> Option<String> {
        let old = format!("{APP_ID}.desktop");
        text.contains(&old).then(|| text.replace(&old, current))
    }

    /// Points a default that names Yapfast's entry at `current`, an entry's
    /// file name, in the person's `mimeapps.list`.
    pub(crate) fn retarget_defaults(current: &str) {
        let Some(list) = config().map(|config| config.join("mimeapps.list")) else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&list) else {
            return;
        };
        if let Some(text) = retargeted(&text, current)
            && let Err(error) = std::fs::write(&list, text)
        {
            tracing::warn!(%error, "could not point the link defaults at Icebreak");
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_default_naming_the_old_entry_names_the_new_one() {
            let list = "[Default Applications]\nx-scheme-handler/discord=io.github.yapfast.Yapfast.desktop;\n";
            assert_eq!(
                retargeted(list, "new.desktop").unwrap(),
                "[Default Applications]\nx-scheme-handler/discord=new.desktop;\n"
            );
            assert_eq!(retargeted("[Default Applications]\n", "new.desktop"), None);
        }

        #[test]
        fn the_old_autostart_entry_is_in_the_autostart_folder() {
            assert_eq!(
                autostart_entry(Path::new("/c")),
                Path::new("/c/autostart/io.github.yapfast.Yapfast.desktop")
            );
        }
    }
}
