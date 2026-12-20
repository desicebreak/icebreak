//! What a conversation's header opens: its pinned messages, a search of a
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
#[cfg(feature = "discord")]
pub use icebreak_discord::search::MAX_LENGTH;

/// Without Discord nothing is searched: a search is Discord's.
#[cfg(not(feature = "discord"))]
pub const MAX_LENGTH: usize = 512;
