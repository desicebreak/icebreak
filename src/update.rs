//! The desktop's updater: how this copy was installed, and replacing it with
//! a newer release.
//!
//! Settings' About page can look the releases up on GitHub, say what it found
//! and, when a person presses Update and restart, install it ([`install`]).
//! The list, the comparison and the notes are `icebreak_releases`'s, which a
//! phone uses too; [`source`] says who updates this copy. [`check`] is the one
//! small request when a person turns the check on or presses Check now.
//!
//! The check is off until it's turned on: Icebreak makes no request of its own
//! to GitHub otherwise, and it installs only what a person asked for. See
//! docs/packaging.md.

#[cfg(test)]
pub use icebreak_releases::Version;
pub use icebreak_releases::{Asset, Release};

pub mod install;
mod legacy;
pub mod signature;
mod source;

pub use source::{Source, source};

/// This build's own version, which the requests name.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The client every request here uses (`icebreak_releases::client`).
pub(crate) fn client() -> Result<reqwest::Client, String> {
    icebreak_releases::client(VERSION)
}

/// Asks GitHub for the releases.
pub async fn check() -> Result<Vec<Release>, String> {
    icebreak_releases::check(VERSION).await
}
