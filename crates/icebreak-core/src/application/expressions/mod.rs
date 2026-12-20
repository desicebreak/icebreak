//! The expressions area: GIFs, stickers, polls and reactions.

pub mod gifs;
pub mod polls;
pub mod reactions;
pub mod stickers;

pub(crate) use stickers::room_server;

/// The area's traits.
pub mod traits {
    pub use super::gifs::GifsActions;
    pub use super::polls::{PollsActions, PollsQueries};
    pub use super::reactions::ReactionsActions;
    pub use super::stickers::{StickersActions, StickersQueries};
}

/// What this area's behaviour may call: the traits of the areas below it and its own.
pub(crate) mod prelude {
    pub use super::traits::*;
    pub use crate::application::conversation::prelude::*;
}
