//! The conversation area: what the person does in a conversation, the rooms around it and
//! what the application keeps of them.

mod emoji;
mod pictures;
mod remembered;

pub use emoji::{EmojiActions, EmojiQueries};
pub use pictures::{PicturesActions, PicturesQueries};
#[cfg(test)]
pub(crate) use remembered::shelved;
pub use remembered::{RememberedActions, RememberedQueries};
