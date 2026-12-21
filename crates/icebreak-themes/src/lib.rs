//! Themes: the window's colours as data (`theme`), and themes as packages
//! (`themes`), which change how Icebreak looks and never what it does. See
//! `docs/themes.md`.

pub mod theme;
pub mod themes;

#[cfg(test)]
mod legacy_tests;
