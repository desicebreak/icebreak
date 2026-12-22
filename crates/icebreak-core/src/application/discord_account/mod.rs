//! The linked Discord account: its friends and requests, linking, the custom status, and what its views ask for.

mod friends;
mod linking;
#[cfg(feature = "discord")]
mod links;
mod saved;
mod view;

/// The traits of the linked Discord account's methods.
pub mod traits {
    pub use super::friends::DiscordFriends;
    pub use super::linking::DiscordLinking;
    #[cfg(feature = "discord")]
    pub use super::links::OpenLinks;
    pub use super::saved::DiscordSaved;
    #[cfg(feature = "discord")]
    pub use super::view::DiscordViews;
}
