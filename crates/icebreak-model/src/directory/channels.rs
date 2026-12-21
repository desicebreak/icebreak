//! How a server's channels and categories are laid out, what each is, and
//! what the channel list follows and pins: what dragging, channel menus,
//! Browse Channels and channel settings ask.

use std::collections::HashSet;

use crate::chat::{
    BrowsedChannel, ChannelFacts, ChannelLayout, ChannelOverwrite, FollowChange, ListFollow,
    ThreadRights,
};

/// What an account knows of its servers' channels. `room` is a channel's
/// or category's room id, `server` a server id, and `place` either.
pub trait Channels {
    /// The channels and categories of the server a place is in, as
    /// dragging them sees them.
    fn channel_layout(&self, place: &str) -> Option<ChannelLayout<'_>> {
        let _ = place;
        None
    }

    /// What a channel or thread is.
    fn channel_facts(&self, room: &str) -> Option<ChannelFacts> {
        let _ = room;
        None
    }

    /// The overwrites a channel or category keeps, as the network has them.
    fn overwrites(&self, room: &str) -> Option<Vec<ChannelOverwrite>> {
        let _ = room;
        None
    }

    /// The permission bits this account would hold in a channel whose
    /// overwrites were `overwrites`.
    fn overwritten(&self, room: &str, overwrites: &[ChannelOverwrite]) -> Option<u64> {
        let _ = (room, overwrites);
        None
    }

    /// The permission bits this account holds across the server a place
    /// is in; every bit for its owner or an administrator.
    fn held_bits(&self, place: &str) -> Option<u64> {
        let _ = place;
        None
    }

    /// What this account may do with a thread.
    fn thread_rights(&self, room: &str) -> Option<ThreadRights> {
        let _ = room;
        None
    }

    /// How the channel list follows a channel or category while it shows
    /// only those followed; none while it shows them all, and for a thread.
    fn list_follow(&self, room: &str) -> Option<ListFollow> {
        let _ = room;
        None
    }

    /// The flags that follow a channel or category in the channel list, or
    /// stop following it.
    fn follow_flags(&self, room: &str, follow: bool) -> Option<u64> {
        let _ = (room, follow);
        None
    }

    /// The flags that pin a channel to the top of the list, or unpin it.
    fn pin_flags(&self, room: &str, pin: bool) -> Option<u64> {
        let _ = (room, pin);
        None
    }

    /// What turning a server's Show All Channels on or off asks for: its
    /// flags, and the channels followed from then on, by the server's own
    /// ids, each with its flags.
    fn show_all_change(&self, server: &str, show: bool) -> Option<(u64, Vec<(String, u64)>)> {
        let _ = (server, show);
        None
    }

    /// What following a channel or category from Browse Channels, or
    /// stopping, asks for.
    fn browse_follow(&self, room: &str, follow: bool) -> Option<FollowChange> {
        let _ = (room, follow);
        None
    }

    /// Browse Channels' rows for a server: the channels outside any
    /// category, then each category's heading and its channels.
    fn browse_rows(&self, server: &str) -> Option<Vec<BrowsedChannel>> {
        let _ = server;
        None
    }

    /// The room id of the channel an invite from someone's menu lands them
    /// in.
    fn invite_channel(&self, server: &str) -> Option<String> {
        let _ = server;
        None
    }

    /// The server's own ids of the channels and threads, of the server a
    /// place is in, whose type is one of `types`, as an app's select menu
    /// offers them.
    fn channels_of_types(&self, place: &str, types: &[u64]) -> Option<HashSet<&str>> {
        let _ = (place, types);
        None
    }
}
