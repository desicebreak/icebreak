//! The application's state: its types and what reads them, below every area's behaviour.
//! See `plans/crate-split.md`, section 3.

mod imports;
use imports::*;
// Until every area's types are in `state`: the root's names.
#[allow(unused_imports)]
use crate::application::*;

mod accessors_a;
mod accessors_b;
mod accessors_c;
mod app_state;
mod application;
pub mod gifs;
mod misc;
pub mod polls;
pub mod reactions;
pub mod stickers;

pub use super::action::*;
pub use app_state::*;
pub use application::*;
pub use gifs::{AskedPicture, GifPicker, GifPicture, GifView};
pub use misc::*;
pub use polls::{
    ANSWER_LIMIT, DraftAnswer, POLL_ANSWERS, POLL_HOURS, PollDraft, PollEdit, QUESTION_LIMIT,
};
pub use reactions::{ReactionTip, ReactionsWindow, TIP_PEOPLE};
pub use stickers::{
    FREQUENT_STICKERS, SEARCH_RESULTS, ServerStickers, StickerPicker, StickerPicture, StickerUse,
};

/// Everything an area's behaviour names: the state, the action and effect types and the
/// common imports.
pub mod prelude {
    pub use super::imports::*;
    pub use super::*;
}
