//! keep-yapfast-file
//!
//! What a plugin written for Yapfast, before the project was renamed Icebreak,
//! still says. Everything here exists so those plugins keep loading, and goes
//! when the compatibility ends (see `docs/legacy.md`): delete this module, the
//! calls to it, and the `alias` on `min_icebreak` in `manifest.rs`.
//!
//! The rename script (`rename-to-icebreak`) leaves a file alone that carries
//! the marker in its first line, so the old names below stay as they are.

/// The old name of the `min_icebreak` manifest key, accepted as an alias.
/// The same text is the `alias` in `manifest.rs`; a test there keeps the two together.
pub const MIN_VERSION_KEY: &str = "min_yapfast";

/// Whether a plugin's name, already lowercased and stripped of everything but
/// letters and digits, spells the old product name, which a plugin may not
/// take any more than the new one: people know it.
pub fn reserved(letters: &str) -> bool {
    letters.contains("yapfast")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_name_stays_reserved() {
        assert!(reserved("yapfastupdate"));
        assert!(!reserved("icebreak"));
    }

    #[test]
    fn the_old_version_key_is_read_as_the_new_one() {
        let manifest = |key: &str| {
            format!(
                "api = 1\nid = \"com.example.old\"\nname = \"Old\"\nversion = \"1.0.0\"\n\
                 {key} = \"0.4.0\"\n\
                 [[commands]]\nname = \"old\"\ndescription = \"Does it\"\n"
            )
        };
        let old = crate::PluginManifest::parse(&manifest(MIN_VERSION_KEY)).unwrap();
        let new = crate::PluginManifest::parse(&manifest("min_icebreak")).unwrap();
        assert_eq!(old.min_icebreak, new.min_icebreak);
        assert!(old.min_icebreak.is_some());
    }
}
