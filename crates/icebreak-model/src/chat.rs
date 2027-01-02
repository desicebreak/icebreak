//! What the chat is about: rooms, servers, members, messages, pictures and the
//! small values around them. The protocol that carries them is `protocol`.
use std::{num::NonZeroU64, path::PathBuf, sync::Arc};

use crate::{capability::RoomCapabilities, network::Network};

mod channels;
mod discovery;
mod embeds;
mod game_card;
mod media;
mod members;
mod messages;
mod packed;
mod pictures;
mod profile;
mod roles;
mod rooms;
mod saved;
mod search;
mod servers;
mod snippets;
mod threads;
mod uploads;

pub use crate::emoji::{wire_edited, wire_emoji, wire_locked};
pub use channels::{
    BrowsedChannel, BrowsedKind, ChannelFacts, ChannelLayout, ChannelOverwrite, FollowChange,
    ForumInfo, LayoutEntry, LayoutKind, ListFollow, ReadMarks, ThreadRights,
};
pub use discovery::{
    DiscordEmojis, DiscoverableServer, DiscoveryPage, FavoriteGif, GIF_CARD, GIF_TILE, Gif,
    GifCategory, HOLDS_EXPRESSIONS, InvitePreview, JoinedServer, MOST_FAVORITE_STICKERS, PlaceUses,
    STICKER_TILE_SIZE, ServerPreview, ServerStickers, Sticker, StickerCollection, TagServer,
    TagServerAnswer,
};
pub use embeds::{
    Beside, ButtonStyle, Card, CardButton, CardOption, CardRow, Embed, EmbedField, ForwardOrigin,
};
pub use game_card::{GameCard, GameCardUnder, GameItem, GameStat};
pub use media::{
    Attachment, Placement, Video, VideoCommand, VoiceMessage, VoicePlayback, VoiceTuning,
};
pub use members::{
    AccountPresence, ChatMember, Contact, Delivery, MentionGroup, Presence, Reply, RoomIndex,
    UsedCommand,
};
pub use messages::{
    ChatMessage, NewPoll, NewPollAnswer, Notice, NoticeKind, Poll, PollAnswer, continues_group,
    first_new,
};
pub use packed::{PackedBytes, PackedPixels, Unpack};
pub use pictures::{
    Animation, AnimationFile, AnimationFormat, AnimationReader, DecodeFrames, FrameDecoder,
    FrameSource, Frames, MakePixels, Picture, PixelBuffer, PixelSource, Pixels, Storage,
    set_pixel_buffers,
};
pub use pictures::{Icon, IconSource};
pub use profile::{
    EFFECT_PICTURE, EffectLayer, NameStyle, Nameplate, Profile, ProfileBadge, ProfileBadgeLevel,
    ProfileConnection, ProfileEffect, ProfileFrameLayer, ProfileFriend, ProfileGame, ProfileRole,
    ProfileServer, ProfileWidget, RecentActivity, ServerTag, Wishlist, WishlistItem, WishlistPlace,
    is_frame_layer, moving_banner,
};
pub use roles::{PermissionLock, RoleLock, RoleRules, RoleTable, ServerInfo};
pub use rooms::{
    Blocked, ChannelMark, ChatRoom, CustomStatus, Friend, FriendRequest, GroupAvatar,
    KEPT_CHANNELS, KEPT_MESSAGES, MAX_FILES, MarkKind, Playing, REQUESTS, Reacts, RequestPreview,
    SPAM,
};
pub use saved::SavedMessage;
pub use search::{
    EMOJI_PICTURE_SIZE, EmojiSet, MOST_FAVORITE_EMOJIS, MentionsQuery, Reaction, Reactor,
    SearchHit, SearchSort, Searched, Topic, UnreadPage,
};
pub use servers::{
    ChannelFavorite, ChannelKind, ChannelPlacement, ChannelSettings, ChatServer, EventPlace,
    ListedCategory, Muting, NewEvent, NotificationChange, Notifications, NotifyLevel, Permission,
    Permissions, Role, ServerEvent, ServerFolder, ServerNotifications, ServerPrivacy, ServerRole,
    ThreadEdit, VoicePerson, VoiceRegion,
};
pub use snippets::{notification_text, plain_snippet, plain_text, reply_snippet, sort_members};
pub use threads::{
    CustomEmoji, ForumTag, ListedThread, PostStarter, PostStarters, RecentMessage, ShownEmoji,
    ThreadLink, ThreadPerson,
};
pub use uploads::{
    MAX_DESCRIPTION, OutgoingFile, Refusal, Staged, file_size, share_list, share_slice, sync_list,
};

/// The text limit Icebreak enforces before queueing a message or an edit.
pub const MAX_MESSAGE_BYTES: usize = 16_000;
/// Larger downloads only get a file card, never an inline preview.
pub const MAX_PREVIEW_DOWNLOAD_BYTES: usize = 20 * 1024 * 1024;
/// The largest picture the viewer downloads: a GIF at its size there can be
/// many times its preview.
pub const MAX_VIEW_DOWNLOAD_BYTES: usize = 128 * 1024 * 1024;
pub const PREVIEW_WIDTH: u32 = 550;
pub const PREVIEW_HEIGHT: u32 = 400;
/// The pictures a pinned message's or a search result's card shows at
/// most; it names the rest.
pub const FOUND_PICTURES: usize = 4;
/// How many of a channel's newest messages peeking at it shows.
pub const PEEK_MESSAGES: usize = 6;
/// How many of a channel's unread messages the inbox's Unreads tab shows,
/// the oldest first, before its "View all unreads", as Discord's does.
pub const INBOX_UNREADS: usize = 25;
/// The image viewer shows pictures up to this size, so a full-size photo
/// costs at most about 9 MiB while it's open.
pub const VIEW_WIDTH: u32 = 1920;
pub const VIEW_HEIGHT: u32 = 1200;
pub const VIEW_AVATAR_SIDE: u32 = 512;
/// A larger avatar used only by the image viewer, like the marked profile effects.
pub const VIEW_AVATAR: &str = "#avatar-view";

/// What someone is doing on Discord: a game, music, a stream or a Hang
/// status, shared as the gateway parsed it.
pub use crate::activity::{
    Activities, Activity, ActivityButton, Kind as ActivityKind, RichButtons,
};

/// Where a member list's members fall in a list sized to its full count,
/// as Discord's client lays out a server channel's: a heading over each
/// group, then a row for each of its members, sent or not. Rows Discord
/// hasn't sent show as placeholders.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MemberRows {
    /// The rows in all, headings included.
    pub total: usize,
    /// Each group's heading: its row, its text with its size, such as
    /// `Online — 12`, and the address of its role's picture.
    pub headings: Vec<(usize, String, Option<Arc<str>>)>,
    /// The row of each member in the list, in its order.
    pub members: Vec<usize>,
}

/// What the member list's Activity panel shows, from Discord's feed.
pub use crate::activity_feed::{Entry as FeedEntry, Person as FeedPerson};

/// The apps' commands a place offers, as Discord's command indexes list
/// them; see [`crate::commands`].
pub use crate::commands::CommandIndex;
