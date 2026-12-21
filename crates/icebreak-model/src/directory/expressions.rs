//! The custom emoji and stickers an account's servers offer, and whether
//! the account may use them where it's writing.
//!
//! A server's own id here is the one its network writes (a Discord guild's
//! snowflake), as [`EmojiSet::id`] and [`ServerStickers::id`] carry it; a
//! room is the app's room id.

use std::{any::Any, collections::HashSet, fmt, sync::Arc};

use crate::chat::{CustomEmoji, EmojiSet, ServerStickers};

/// A list a network shares as it holds it, to tell later whether it
/// changed: two tokens are the same list when they hold the same
/// allocation. A token keeps its list alive, so a list that went can't
/// leave its address to a new one that would pass for it.
#[derive(Clone)]
pub struct ListToken(Arc<dyn Any + Send + Sync>);

impl ListToken {
    pub fn new<T: Any + Send + Sync>(list: Arc<T>) -> Self {
        Self(list)
    }

    /// Whether both are the same list, unchanged.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for ListToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ListToken({:p})", Arc::as_ptr(&self.0))
    }
}

/// What an account knows of its servers' emoji and stickers.
pub trait Expressions {
    /// Whether the account has the subscription that reaches every
    /// server's emoji and stickers, and animated emoji: Discord's Nitro.
    fn nitro(&self) -> bool {
        false
    }

    /// Every server's custom emoji, by server, the server `room` is in
    /// first, each saying whether this account may use it in `room`: one
    /// its server's boosts no longer cover never; the room's own server's
    /// without Nitro if it's still; another server's with Nitro where
    /// `external`, the room letting it use other servers' emoji. `unlock`
    /// lists those the boosts no longer cover too. A server with none
    /// listed is left out.
    fn emoji_sets(&self, room: Option<&str>, external: bool, unlock: bool) -> Vec<EmojiSet> {
        let _ = (room, external, unlock);
        vec![]
    }

    /// The custom emoji among `ids` its server's boosts cover, as
    /// [`Self::emoji_sets`] has them for `room`.
    fn emoji_by_id(
        &self,
        room: Option<&str>,
        external: bool,
        ids: &HashSet<&str>,
    ) -> Vec<CustomEmoji> {
        let _ = (room, external, ids);
        vec![]
    }

    /// The first emoji of any server whose boosts cover it named `name`:
    /// `:name:`, or `name:id`; as a status shows it.
    fn status_emoji(&self, name: &str) -> Option<CustomEmoji> {
        let _ = name;
        None
    }

    /// The server id of the server whose emoji this is.
    fn emoji_server(&self, emoji: &str) -> Option<String> {
        let _ = emoji;
        None
    }

    /// The server id of the server whose sticker this is.
    fn sticker_server(&self, sticker: &str) -> Option<String> {
        let _ = sticker;
        None
    }

    /// A server's emoji list as it holds it now, by its server id, to tell
    /// whether it changed since.
    fn emoji_list(&self, server: &str) -> Option<ListToken> {
        let _ = server;
        None
    }

    /// Every server's stickers its boosts cover, with those they don't when
    /// `unlocked`, each with its picture at the picker's tile size.
    fn server_stickers(&self, unlocked: bool) -> Vec<ServerStickers> {
        let _ = unlocked;
        vec![]
    }

    /// The ids of the servers' stickers their boosts no longer cover.
    fn unavailable_stickers(&self) -> HashSet<String> {
        HashSet::new()
    }

    /// Each server's sticker list as it holds it now, by the server's own
    /// id, to tell whether it changed since.
    fn sticker_lists(&self) -> Vec<(String, ListToken)> {
        vec![]
    }

    /// The pictures, at the picker's tile size, of the stickers a server's
    /// boosts cover, by the server's own id.
    fn sticker_pictures(&self, server: &str) -> Vec<String> {
        let _ = server;
        vec![]
    }

    /// The address of a sticker's picture at the picker's tile size, by its
    /// id and its [`crate::chat::Sticker::format`].
    fn sticker_picture(&self, id: &str, format: u64) -> Option<String> {
        let _ = (id, format);
        None
    }
}
