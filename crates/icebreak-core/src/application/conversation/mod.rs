//! The conversation area: what the person does in a conversation, the rooms around it and
//! what the application keeps of them.

pub mod emoji;
pub mod pictures;
pub mod remembered;

#[cfg(test)]
pub(crate) use remembered::shelved;

/// The area's traits.
pub mod traits {
    pub use super::emoji::{EmojiActions, EmojiQueries};
    pub use super::pictures::{PicturesActions, PicturesQueries};
    pub use super::remembered::{RememberedActions, RememberedQueries};
}
