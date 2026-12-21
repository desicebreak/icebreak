//! The expressions area: GIFs, stickers, polls and reactions.

use icebreak_app_state::prelude::*;

pub mod gifs;
pub mod polls;
pub mod reactions;
pub mod stickers;

/// The area's traits.
pub mod traits {
    pub use super::gifs::GifsActions;
    pub use super::polls::{PollsActions, PollsQueries};
    pub use super::reactions::ReactionsActions;
    pub use super::stickers::{StickersActions, StickersQueries};
}

/// What this area's behaviour may call: the traits of the areas below it and its own.
pub mod prelude {
    pub use super::traits::*;
    pub use icebreak_app_conversation::prelude::*;
}
