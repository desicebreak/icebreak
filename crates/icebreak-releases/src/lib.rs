//! Icebreak's releases and builds, as the desktop program and the phone app
//! both need them: which build this is ([`BuildInfo`]), the releases GitHub
//! lists, and whether one of them is newer. Neither installs anything from
//! here: the desktop's updater is the root crate's, and a phone only opens
//! the release's page.

mod build_info;
#[cfg(feature = "check")]
mod list;
#[cfg(feature = "check")]
mod looked;
#[cfg(feature = "check")]
mod notes;

pub use build_info::{BuildInfo, Channel};
#[cfg(feature = "check")]
pub use list::{Asset, Outcome, Release, Version, check, client, decide, parse_releases};
#[cfg(feature = "check")]
pub use looked::Looked;
