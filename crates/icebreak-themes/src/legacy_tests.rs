//! keep-yapfast-file
//!
//! A theme written by Yapfast, before the rename, is not read: `docs/legacy.md`.

#[test]
fn a_theme_of_the_old_name_is_refused() {
    let file = "format = \"yapfast-theme\"\nversion = 1\nname = \"Plum\"\nbase = \"yap\"\n[colours]\nchat = \"#102030\"\n";
    assert!(crate::theme::import(file.as_bytes()).is_err());
}

#[test]
fn a_theme_in_the_old_json_form_is_refused() {
    let file = br##"{"format": "yapfast-theme", "version": 1, "name": "Plum", "base": "yap", "colours": {"chat": "#102030"}}"##;
    assert!(crate::theme::import(file).is_err());
    let package =
        r#"{"theme_api": 1, "id": "com.example.plum", "name": "Plum", "version": "1.0.0"}"#;
    assert!(crate::themes::package::Package::parse(package).is_err());
}
