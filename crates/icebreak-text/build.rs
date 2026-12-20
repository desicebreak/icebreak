//! Compiles the gettext catalogues in assets/translations into the tables
//! `i18n` includes.

#[path = "build/translations.rs"]
mod translations;

fn main() {
    translations::compile();
}
