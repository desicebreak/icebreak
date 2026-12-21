//! What the application needs above its areas: `dispatch` and `apply`, which send every action
//! and event to the area that handles it, the linked Discord account's methods, and the
//! hook tables' `install`. The state is `icebreak-app-state` and the areas are the
//! `icebreak-app-*` crates; see `docs/architecture.md`.

mod account_view;
pub mod discord_account;
mod dispatch;
mod network_taps;
pub use dispatch::{install, new_application};
#[cfg(all(feature = "discord", any(test, feature = "test-fixtures")))]
mod member_fixture;
#[cfg(all(feature = "discord", any(test, feature = "test-fixtures")))]
pub use member_fixture::{
    discord_hidden, discord_networks, discord_snapshot, discord_view, member_server, with_clubs,
};

/// The traits this crate defines on `Application`: the linked Discord account's methods and
/// the dispatcher's. The areas' traits come from their crates' preludes.
pub(crate) mod prelude {
    pub use super::account_view::AccountViews;
    pub use super::discord_account::traits::*;
    pub use super::dispatch::*;
    #[cfg(all(test, feature = "discord"))]
    pub use icebreak_discord_text::discord;
}

#[cfg(test)]
mod tests;
