//! The linked Discord account: its friends and requests, linking, the custom status, and what its snapshots list.

mod friends;
mod linking;
mod snapshot;

/// The traits of the linked Discord account's methods.
pub mod traits {
    pub use super::friends::DiscordFriends;
    pub use super::linking::DiscordLinking;
    pub use super::snapshot::DiscordSnapshots;
}
