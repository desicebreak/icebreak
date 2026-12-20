//! Dragging a Discord server's channels and categories to move them in its
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::chat::ChannelPlacement;
#[cfg(feature = "discord")]
use crate::chat::Permission;
#[cfg(feature = "discord")]
use icebreak_discord::marked::{MarkedChannel, MarkedServer};

/// Where a dragged channel or category lands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Landing {
    /// Before or after another of its kind, by room id: a text or a voice
    /// channel, or a category.
    Before(String),
    After(String),
    /// First or last of its kind in a category, by room id, or with none
    /// among the channels outside any.
    First(Option<String>),
    Last(Option<String>),
}

/// Asks whether a channel dragged into a category takes the category's
/// permissions, as Discord's client asks when the channel's matched its
/// old category's, or it had none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveSync {
    /// The channel's and the category's names.
    pub channel: String,
    pub category: String,
    /// The move, sent once answered: the server's id, the channel's room
    /// id, and where everything goes.
    pub server: String,
    pub room: String,
    pub placements: Vec<ChannelPlacement>,
}
