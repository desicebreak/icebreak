//! keep-yapfast-file
//!
//! What a plugin written for Yapfast, before the project was renamed Icebreak,
//! still says. Everything here exists so those plugins keep loading, and goes
//! when the compatibility ends (see `docs/legacy.md`): delete this module, the
//! calls to it, and the `alias` on `min_icebreak` in `manifest.rs`.
//!
//! The rename script (`rename-to-icebreak`) leaves a file alone that carries
//! the marker in its first line, so the old names below stay as they are.

use std::path::{Path, PathBuf};

/// What a plugin's folder called its manifest.
pub const MANIFEST_FILE: &str = "yapfast-plugin.json";

/// The old name of the `min_icebreak` manifest key, accepted as an alias.
/// The same text is the `alias` in `manifest.rs`; a test there keeps the two together.
pub const MIN_VERSION_KEY: &str = "min_yapfast";

/// Whether a plugin's name, already lowercased and stripped of everything but
/// letters and digits, spells the old product name, which a plugin may not
/// take any more than the new one: people know it.
pub fn reserved(letters: &str) -> bool {
    letters.contains("yapfast")
}

/// Whether a manifest's text is the old JSON form: Yapfast's manifest was JSON,
/// and a plugin kept under its file name still is. TOML never starts with `{`.
pub fn is_json(text: &str) -> bool {
    text.trim_start().starts_with('{')
}

/// The manifest in `folder`: the current one, or the old name's file when only
/// that is there. With neither, the current name, for the error to name.
pub fn manifest_in(folder: &Path, current: &str) -> PathBuf {
    let path = folder.join(current);
    if path.is_file() {
        return path;
    }
    let old = folder.join(MANIFEST_FILE);
    if old.is_file() { old } else { path }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("icebreak-legacy-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn a_manifest_in_the_old_json_form_is_still_read() {
        let text = r#"{ "api": 1, "id": "com.example.old", "name": "Old", "version": "1.0.0", "entry": "plugin.luau" }"#;
        assert!(is_json(text));
        assert!(!is_json("api = 1\nid = \"com.example.old\"\n"));
        let manifest = crate::PluginManifest::parse(text).expect("the old form reads");
        assert_eq!(manifest.name, "Old");
    }

    #[test]
    fn the_old_manifest_name_is_found_when_it_is_the_only_one() {
        let folder = folder("manifest");
        let current = folder.join("icebreak-plugin.toml");
        assert_eq!(manifest_in(&folder, "icebreak-plugin.toml"), current);
        std::fs::write(folder.join(MANIFEST_FILE), "{}").unwrap();
        assert_eq!(
            manifest_in(&folder, "icebreak-plugin.toml"),
            folder.join(MANIFEST_FILE)
        );
        std::fs::write(&current, "{}").unwrap();
        assert_eq!(manifest_in(&folder, "icebreak-plugin.toml"), current);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_old_name_stays_reserved() {
        assert!(reserved("yapfastupdate"));
        assert!(!reserved("icebreak"));
    }

    #[test]
    fn the_old_version_key_is_read_as_the_new_one() {
        let manifest = |key: &str| {
            format!(
                r#"{{"api": 1, "id": "com.example.old", "name": "Old", "version": "1.0.0",
                    "{key}": "0.4.0", "commands": [{{"name": "old", "description": "Does it"}}]}}"#
            )
        };
        let old = crate::PluginManifest::parse(&manifest(MIN_VERSION_KEY)).unwrap();
        let new = crate::PluginManifest::parse(&manifest("min_icebreak")).unwrap();
        assert_eq!(old.min_icebreak, new.min_icebreak);
        assert!(old.min_icebreak.is_some());
    }
}
