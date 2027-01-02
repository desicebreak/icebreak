//! Discord servers, channels and DMs in Icebreak's lists. They appear as servers,
//! channels and DMs with ids that can't collide with Matrix ones, so the
//! rail, channel list, DM list, timeline, voice dock and the one-call rule
//! cover them. A DM's id takes `@me` for its server, as in Discord's links.
//! The ids are `icebreak-model`'s, and every build has them: `icebreak-core`'s
//! `discord` module is this one with `discord`, and no-ops without it.

use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use futures_util::future::{AbortHandle, AbortRegistration, Abortable};
use icebreak_discord_api::service::{Conversation, Discord, Snapshot, VoiceMember, VoiceStates};
use icebreak_discord_proto::{
    marked::{MarkedChannel, MarkedServer},
    ready::{Access, PRIVATE},
};
use tokio::{
    sync::{Notify, mpsc::UnboundedSender},
    task::JoinSet,
};

use icebreak_model::{
    chat::{ChatRoom, ChatServer, Permissions, Reacts, VoicePerson},
    network::Network,
};
use icebreak_protocol::chat::{Event, MediaEvent};

// Discord's ids, by the paths the Discord crates name them.
use icebreak_discord_proto::ids::FOLDER_PREFIX;
pub use icebreak_discord_proto::ids::{
    DM_GUILD, PREFIX, parse_folder, parse_room, parse_server, room_id, sender_id, sender_user,
    server_id,
};
pub use icebreak_model::ids::item_order;

mod index;
mod links;
pub use icebreak_discord_proto::ready::allowed as permissions;
mod new_posts;
mod picture_sizes;
mod pictures;
mod prefetch;
mod rooms;
mod turns;
mod view;

pub use icebreak_discord_proto::threads::{
    forum_tags, listed_thread, post_starter, recent_message, shown_emoji, snowflake_ms,
};
use icebreak_discord_proto::threads::{one_line, read_item};
pub use index::{Index, index, presence, server_tag};
use index::{in_voice, voice_person};
pub use links::{emoji_markup, emoji_picture, invite_codes, status_parts};
use permissions::allowed;
pub(crate) use pictures::{Pictures, read_kept};
use prefetch::Prefetch;
use rooms::{dm_room, server_rooms};
use turns::{Backoff, locked};
pub(crate) use turns::{Turn, Turns};
pub use view::Views;

pub use icebreak_model::chat::{KEPT_CHANNELS, KEPT_MESSAGES, REQUESTS, SPAM};

/// The games this device names itself: an executable, by file name or full
/// path, and the game to show for it. Detection running takes them at once.
pub fn set_custom_games(games: &[(String, String)]) {
    icebreak_discord_api::game_detection::custom_games::set(
        games
            .iter()
            .map(|(executable, name)| {
                icebreak_discord_api::game_detection::custom_games::CustomGame {
                    executable: executable.clone(),
                    name: name.clone(),
                }
            })
            .collect(),
    );
}

/// The programs and games this device never shows as the game being played,
/// each an executable (a file name or a full path) or the name shown after
/// Playing. Detection running takes them at once.
pub fn set_blocked_games(blocked: &[String]) {
    icebreak_discord_api::game_detection::custom_games::set_blocked(blocked.to_vec());
}

/// The games the running programs are taken for now, each by the name that
/// would show after Playing; none while detection isn't scanning, as when
/// sharing the game is off.
pub fn detected_games() -> Vec<String> {
    icebreak_discord_api::game_detection::custom_games::detected()
}

use icebreak_model::chat::is_frame_layer;

/// Icons and avatars are small; anything larger isn't one.
const MAX_PICTURE_BYTES: usize = 4 * 1024 * 1024;
/// Profile banners, at the full profile's width; Discord's are 5:2.
const BANNER_SIZE: (u32, u32) = (600, 240);
/// Decorations and nameplates. A decoration is 288 pixels square, shrunk to
/// show on the card's 96 pixels as sharply as an avatar on its 80. A nameplate,
/// 448x84 or 672x126, is shrunk to the smaller, twice a row's height.
const COLLECTIBLE_SIZE: (u32, u32) = (448, 160);
/// A layer of a profile frame, about as wide as a card draws it past its
/// sides; a rail runs the card's height. Shrinking one twice as wide when
/// it's drawn leaves its edges jagged.
const FRAME_SIZE: (u32, u32) = (460, 1600);
/// The most a profile badge's icon is decoded at: twice the 20px it shows at.
const BADGE_SIZE: u32 = 40;
/// A badge pack's picture whole, as Server Tag cuts its five badges out of it.
const BADGE_PACK_SIZE: (u32, u32) = (600, 440);
/// A sticker on the picker's tile.
const STICKER_SIZE: (u32, u32) = (
    icebreak_discord_proto::stickers::TILE_SIZE,
    icebreak_discord_proto::stickers::TILE_SIZE,
);
/// The most a profile effect's picture is decoded at: Discord's are 450 by 880
/// pixels, and cover a card of 340 pixels or so.
const EFFECT_SIZE: (u32, u32) = (340, 680);
/// Pictures downloading at once. They have turns of their own, apart from
/// the previews' (see `Api::download`), so neither waits behind the other.
const PARALLEL_DOWNLOADS: usize = if icebreak_discord_api::media_policy::PHONE {
    6
} else {
    14
};
/// Pictures decoding at once, from disk or the network.
const PARALLEL_DECODES: usize = 4;
/// Encoded pictures held while downloading or decoding. Keeping room for
/// both preserves the network slots without reading an unbounded
/// number of cached pictures ahead of the four decoders.
const PARALLEL_BUFFERS: usize = PARALLEL_DOWNLOADS + PARALLEL_DECODES;
/// Background cache-fill workers, shared across every prefetch call, enough
/// to keep at least two network slots free for visible pictures.
const PREFETCH_WORKERS: usize = icebreak_discord_api::media_policy::PICTURE_WORKERS;
/// Tries per picture whose download may work later, before its initial
/// shows for good.
const PICTURE_TRIES: u32 = 6;
/// How long downloads wait after a failure, doubling with each one after.
const FIRST_WAIT: Duration = Duration::from_secs(10);
const LAST_WAIT: Duration = Duration::from_secs(5 * 60);

#[cfg(test)]
mod tests;
