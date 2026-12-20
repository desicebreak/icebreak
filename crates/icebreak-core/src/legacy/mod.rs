//! keep-yapfast-file
//!
//! Carrying a Yapfast install over to Icebreak, the project's new name, so
//! nobody starts again: their data folder, their environment, their links,
//! their saved themes. Everything that reads an old name lives in the
//! `legacy` modules, and `docs/legacy.md` lists them. To end the
//! compatibility, delete those modules and the calls to them, which that doc
//! also lists.
//!
//! The rename script (`rename-to-icebreak`) skips every file whose first lines
//! carry the marker above, so the old names here stay as they are.

pub mod directory;
pub mod environment;
#[cfg(feature = "matrix")]
pub mod matrix_keyring;

pub use directory::adopt_directory;
pub use environment::adopt_environment;

/// The link scheme of Yapfast's own links, which Icebreak still opens.
pub const SCHEME: &str = "yapfast";

/// Whether `scheme` is the old scheme of Yapfast's own links.
pub fn is_scheme(scheme: &str) -> bool {
    scheme.eq_ignore_ascii_case(SCHEME)
}

/// Whether a theme's text is the old JSON form: Yapfast's themes were JSON
/// (`theme.json`, and a shared `.json` file), Icebreak's are TOML, which never
/// starts with `{`.
pub fn is_json(text: &str) -> bool {
    text.trim_start().starts_with('{')
}

/// What a theme file written by Yapfast calls its `format`.
pub const THEME_FORMAT: &str = "yapfast-theme";

/// What a theme's `theme.json` called the key now named `min_icebreak`.
pub const THEME_MIN_VERSION_KEY: &str = "min_yapfast";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_scheme_is_recognised_in_any_case() {
        assert!(is_scheme("yapfast"));
        assert!(is_scheme("YAPFAST"));
        assert!(!is_scheme("icebreak"));
        assert!(!is_scheme("discord"));
    }

    #[test]
    fn a_theme_of_the_old_name_still_loads() {
        let file = br##"{"format": "yapfast-theme", "version": 1, "name": "Plum", "base": "yap", "colours": {"chat": "#102030"}}"##;
        assert!(crate::theme::import(file).is_ok());
        let package = crate::themes::package::Package::parse(
            r##"{"theme_api": 1, "id": "com.example.plum", "name": "Plum", "version": "1.0.0",
                "min_yapfast": "0.4.0",
                "variants": {"dark": {"base": "yap", "colours": {"chat": "#2a1a3a"}}}}"##,
        )
        .unwrap();
        assert_eq!(package.min_icebreak.as_deref(), Some("0.4.0"));
        assert!(package.notes.is_empty(), "{:?}", package.notes);
    }
}
