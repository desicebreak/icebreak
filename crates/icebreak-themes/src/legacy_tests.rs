//! The names a Yapfast theme carries, which still read as Icebreak's own;
//! the constants are in `icebreak_core::legacy`, and `docs/legacy.md` lists
//! them.

use icebreak_core::legacy::{THEME_FORMAT, THEME_MIN_VERSION_KEY};

#[test]
fn a_theme_of_the_old_name_still_loads() {
    let file = format!(
        "format = \"{THEME_FORMAT}\"\nversion = 1\nname = \"Plum\"\nbase = \"yap\"\n[colours]\nchat = \"#102030\"\n"
    );
    assert!(crate::theme::import(file.as_bytes()).is_ok());
    let package = crate::themes::package::Package::parse(&format!(
        r##"theme_api = 1
id = "com.example.plum"
name = "Plum"
version = "1.0.0"
{THEME_MIN_VERSION_KEY} = "0.4.0"

[variants.dark]
base = "yap"
colours = {{ chat = "#2a1a3a" }}
"##
    ))
    .unwrap();
    assert_eq!(package.min_icebreak.as_deref(), Some("0.4.0"));
    assert!(package.notes.is_empty(), "{:?}", package.notes);
}

#[test]
fn a_theme_in_the_old_json_form_is_refused() {
    let file = br##"{"format": "yapfast-theme", "version": 1, "name": "Plum", "base": "yap", "colours": {"chat": "#102030"}}"##;
    assert!(crate::theme::import(file).is_err());
    let package =
        r#"{"theme_api": 1, "id": "com.example.plum", "name": "Plum", "version": "1.0.0"}"#;
    assert!(crate::themes::package::Package::parse(package).is_err());
}
