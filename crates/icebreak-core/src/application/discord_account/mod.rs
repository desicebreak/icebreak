//! The linked Discord account: its friends and requests, linking, the custom status, and what its views ask for.

mod friends;
mod linking;
mod view;

/// The traits of the linked Discord account's methods.
pub mod traits {
    pub use super::friends::DiscordFriends;
    pub use super::linking::DiscordLinking;
    #[cfg(feature = "discord")]
    pub use super::view::DiscordViews;
}
