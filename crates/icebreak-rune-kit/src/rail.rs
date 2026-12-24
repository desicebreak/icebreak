//! What the server rail lists, worked out from the core's state only when
//! what it is made from changes (docs/client/navigation.md): the DM home's
//! marks, the unread DMs, Favorites, each server and each folder with its
//! servers while it's open, and the tiles that add and discover. The rows
//! share nothing with the core's rooms but their ids.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    hash::{Hash, Hasher},
    sync::Arc,
};

use crate::discord;
use icebreak_app_state::{AppState, DmScreen, Navigation};
use icebreak_model::chat::{ChatRoom, ChatServer, GroupAvatar, MarkKind};
use icebreak_text::i18n::tr;

/// Discord's colour for a folder that wasn't given one.
pub const FOLDER_COLOR: u32 = 0x5865f2;

/// The id of the Favorites tile, and of the tile that adds a server and the
/// one that discovers.
pub const FAVORITES: &str = "@favorites";
pub const ADD: &str = "+";
pub const DISCOVER: &str = "discover";

/// What the id of a plugin's own tile in its column starts with, so a click
/// on one is told apart from a server's.
pub const PLUGIN_ITEM: &str = "plugin-item:";

/// Which folders a list of items shows open, besides the core's own say:
/// those that stand shut whatever it keeps (a plugin's column has them), and
/// those that stand open whatever it keeps (the column's own list).
#[derive(Clone, Copy, Default)]
pub struct Folders<'a> {
    pub shut: Option<&'a BTreeSet<String>>,
    pub open: Option<&'a BTreeSet<String>>,
}

impl Folders<'_> {
    fn is_open(&self, state: &AppState, id: &str) -> bool {
        let in_set = |set: Option<&BTreeSet<String>>| set.is_some_and(|set| set.contains(id));
        !in_set(self.shut) && (in_set(self.open) || state.open_folders.contains(id))
    }
}

/// What a server's speaker shows, as Discord's server list picks it:
/// someone sharing their screen over someone on camera over anyone in
/// voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Media {
    Voice,
    Video,
    Screen,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// An unread DM, above the servers.
    Dm,
    /// The line between the unread DMs and the servers.
    Divider,
    Favorites,
    Server,
    Folder {
        open: bool,
        tint: u32,
        /// Up to four servers' letters and icons, while it's closed.
        preview: Vec<(String, Option<String>)>,
    },
    /// A server in an open folder, and whether it's the folder's last.
    Nested {
        tint: u32,
        /// The folder it is in.
        parent: String,
        last: bool,
    },
    Add,
    Discover,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    /// A group DM's two faces, while it has no icon of its own.
    pub group: Option<[GroupAvatar; 2]>,
    pub kind: Kind,
    pub selected: bool,
    pub unread: bool,
    pub mentions: u64,
    /// This account is in a call in one of its voice channels.
    pub call: bool,
    pub media: Option<Media>,
    pub unavailable: bool,
}

impl Item {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: Kind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            icon: None,
            group: None,
            kind,
            selected: false,
            unread: false,
            mentions: 0,
            call: false,
            media: None,
            unavailable: false,
        }
    }

    /// Whether a server or folder is dragged, or dropped on.
    pub fn draggable(&self) -> bool {
        match &self.kind {
            Kind::Folder { .. } => true,
            Kind::Server | Kind::Nested { .. } => {
                icebreak_model::ids::split_server(&self.id).is_some()
            }
            _ => false,
        }
    }
}

/// The DM home's marks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Home {
    pub selected: bool,
    pub unread: bool,
    /// DM mentions and incoming friend requests.
    pub mentions: u64,
}

#[derive(Default)]
pub struct Model {
    made_from: Option<u64>,
    pub home: Home,
    pub items: Vec<Item>,
}

impl Model {
    /// Makes the rail again when what it is made from changed; true then.
    pub fn follow(
        &mut self,
        state: &AppState,
        plain_folder_icons: bool,
        shut: &BTreeSet<String>,
    ) -> bool {
        let key = key(state, plain_folder_icons, shut);
        if self.made_from == Some(key) {
            return false;
        }
        self.made_from = Some(key);
        self.home = home(state);
        self.items = items(
            state,
            plain_folder_icons,
            Folders {
                shut: Some(shut),
                open: None,
            },
        );
        true
    }
}

/// What the rail is made from, as one number, so that a frame in which
/// nothing changed compares and allocates nothing.
pub fn key(state: &AppState, plain: bool, shut: &BTreeSet<String>) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    shut.hash(&mut hasher);
    (
        state.list_changes,
        &state.navigation,
        &state.selected,
        state.dm_screen == Some(DmScreen::Discover),
        state.discord().online,
        state.discord().linked,
        state.preview,
    )
        .hash(&mut hasher);
    (
        state.people_changes,
        (state.reading, state.detached),
        (
            state.discord().favorites_visible,
            state.discord().favorites_muted,
        ),
        &state.voice.room,
        state.voice.active(),
        state.voice.sharing.is_some(),
        plain,
    )
        .hash(&mut hasher);
    state.discord().friend_requests.len().hash(&mut hasher);
    hasher.finish()
}

/// Whether `room` is the conversation someone reads: open, its newest
/// message in view and the window in front. Discord's client marks what
/// comes there read as it comes, so the room never shows as unread here.
fn read_now(state: &AppState, room: &ChatRoom) -> bool {
    state.reading && !state.detached && state.selected.as_deref() == Some(room.id.as_str())
}

fn home(state: &AppState) -> Home {
    let mentions: u64 = state
        .rooms
        .iter()
        .filter(|room| room.direct && !read_now(state, room))
        .map(|room| room.mentions)
        .sum();
    let incoming = state
        .discord()
        .friend_requests
        .iter()
        .filter(|request| request.incoming && !request.spam)
        .count() as u64;
    Home {
        selected: state.navigation == Navigation::DirectMessages
            && !(state.selected.is_none() && state.dm_screen == Some(DmScreen::Discover)),
        unread: state
            .rooms
            .iter()
            .any(|room| room.direct && room.unread > 0 && !read_now(state, room)),
        mentions: mentions + incoming,
    }
}

fn hidden_people(state: &AppState) -> HashSet<&str> {
    state
        .discord()
        .blocked
        .iter()
        .map(|blocked| blocked.id.as_str())
        .chain(state.discord().ignored.iter().map(String::as_str))
        .collect()
}

/// A voice channel whose people count on its server's speaker: one this
/// account may see, not a Stage, not the inactive channel, not muted.
fn counted(server: &ChatServer, room: &ChatRoom) -> bool {
    room.voice
        && !room.locked
        && !room.muted
        && room.mark.kind != MarkKind::Stage
        && server.afk_channel.as_deref() != Some(room.id.as_str())
}

/// What a voice channel's people show on its server's speaker.
fn room_media(room: &ChatRoom, hidden: &HashSet<&str>) -> Option<Media> {
    room.people
        .iter()
        .filter(|person| !hidden.contains(person.id.as_str()))
        .map(|person| {
            if person.streaming {
                Media::Screen
            } else if person.video {
                Media::Video
            } else {
                Media::Voice
            }
        })
        .max()
}

/// A server's letters without its icon: the first letter of up to three
/// words, as "Co-op crew" makes "CC".
pub fn server_initials(name: &str) -> String {
    let shown: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(3)
        .collect();
    if shown.is_empty() { "?".into() } else { shown }
}

#[derive(Clone, Copy, Default)]
struct Marks {
    unread: bool,
    mentions: u64,
    call: bool,
    media: Option<Media>,
}

pub fn items(state: &AppState, plain: bool, folders: Folders<'_>) -> Vec<Item> {
    let rooms: HashMap<&str, &Arc<ChatRoom>> = state
        .rooms
        .iter()
        .map(|room| (room.id.as_str(), room))
        .collect();
    let mut items: Vec<Item> = state
        .rooms
        .iter()
        .filter(|room| {
            room.direct
                && !room.request
                && room.category != discord::SPAM
                && !read_now(state, room)
                && (room.unread > 0 || room.mentions > 0)
        })
        .map(|room| Item {
            icon: room.avatar.clone(),
            group: (room
                .capabilities
                .contains(icebreak_model::capability::Capability::GroupDms)
                && room.person.is_none()
                && room.avatar.is_none())
            .then(|| room.group_avatars.clone())
            .flatten(),
            unread: true,
            // Discord counts each of a DM's messages; Matrix counts its
            // unread messages apart from its mentions.
            mentions: room.mentions.max(room.unread),
            ..Item::new(room.id.clone(), room.name.clone(), Kind::Dm)
        })
        .collect();
    items.push(Item::new("divider", "", Kind::Divider));
    if state.discord().linked
        && (state.discord().favorites_visible || state.navigation == Navigation::Favorites)
    {
        items.insert(0, favorites(state));
    }
    let call = state
        .voice
        .active()
        .then_some(state.voice.room.as_deref())
        .flatten();
    // The speaker of the call this account is in: its own screen shared,
    // else anyone on camera in its channel.
    let call_media = || {
        if state.voice.sharing.is_some() {
            Media::Screen
        } else if call
            .and_then(|room| rooms.get(room))
            .is_some_and(|room| room.people.iter().any(|person| person.video))
        {
            Media::Video
        } else {
            Media::Voice
        }
    };
    let hidden = hidden_people(state);
    let marks = |server: &ChatServer| {
        let mut marks = Marks::default();
        let voice = server.discord && !server.unavailable;
        for channel in &server.channels {
            if call == Some(channel.as_str()) {
                marks.call = true;
            }
            let Some(room) = rooms.get(channel.as_str()) else {
                continue;
            };
            if room.direct {
                continue;
            }
            marks.unread = marks.unread
                || room.mentions > 0
                || (room.unread > 0
                    && !server.muted
                    && !room.unlisted
                    && !(server.discord && room.voice));
            marks.mentions += room.mentions;
            if voice
                && counted(server, room)
                && let Some(media) = room_media(room, &hidden)
            {
                marks.media = marks.media.max(Some(media));
            }
        }
        if marks.call {
            marks.media = Some(call_media());
        } else if server.muted {
            marks.media = None;
        }
        marks
    };
    let selected = |server: &ChatServer| matches!(&state.navigation, Navigation::Server(id) if *id == server.id);
    let tile = |server: &ChatServer, kind: Kind, marks: Marks| Item {
        icon: server.icon.clone(),
        selected: selected(server),
        unread: marks.unread,
        mentions: marks.mentions,
        call: marks.call,
        media: marks.media,
        unavailable: server.unavailable,
        ..Item::new(server.id.clone(), server.name.clone(), kind)
    };
    let mut servers = state.servers.iter().map(Arc::as_ref).peekable();
    while let Some(server) = servers.next() {
        let Some(folder) = &server.folder else {
            items.push(tile(server, Kind::Server, marks(server)));
            continue;
        };
        let mut inside = vec![server];
        while let Some(next) = servers.next_if(|next| next.folder.as_ref() == Some(folder)) {
            inside.push(next);
        }
        let open = folders.is_open(state, &folder.id);
        let tint = folder.color.unwrap_or(FOLDER_COLOR);
        let folder_marks: Vec<Marks> = inside.iter().map(|server| marks(server)).collect();
        let (unread, mentions, in_folder_call) =
            folder_marks
                .iter()
                .fold((false, 0, false), |(unread, mentions, any_call), one| {
                    (
                        unread || one.unread,
                        mentions + one.mentions,
                        any_call || one.call,
                    )
                });
        // A closed folder's speaker is only for the call this account is
        // in, as Discord's is.
        let name = folder.name.clone().unwrap_or_else(|| {
            let mut names: Vec<_> = inside
                .iter()
                .take(3)
                .map(|server| server.name.as_str())
                .collect();
            if inside.len() > 3 {
                names.push("…");
            }
            names.join(", ")
        });
        items.push(Item {
            selected: inside.iter().any(|server| selected(server)),
            unread,
            mentions,
            call: in_folder_call,
            media: in_folder_call.then(call_media),
            ..Item::new(
                folder.id.clone(),
                name,
                Kind::Folder {
                    open,
                    tint,
                    preview: if open || plain {
                        Vec::new()
                    } else {
                        inside
                            .iter()
                            .take(4)
                            .map(|server| (server_initials(&server.name), server.icon.clone()))
                            .collect()
                    },
                },
            )
        });
        if open {
            let last = inside.len() - 1;
            for (index, (server, server_marks)) in inside.into_iter().zip(folder_marks).enumerate()
            {
                items.push(tile(
                    server,
                    Kind::Nested {
                        tint,
                        parent: folder.id.clone(),
                        last: index == last,
                    },
                    server_marks,
                ));
            }
        }
    }
    if state.discord().online || state.preview {
        items.push(Item::new(ADD, tr("Join a Server"), Kind::Add));
        items.push(Item {
            selected: state.navigation == Navigation::DirectMessages
                && state.selected.is_none()
                && state.dm_screen == Some(DmScreen::Discover),
            ..Item::new(DISCOVER, tr("Discover"), Kind::Discover)
        });
    }
    items
}

/// As Discord's client marks the tile: the mentions of the channels saved
/// and of their threads, and unread unless Favorites are muted.
fn favorites(state: &AppState) -> Item {
    let saved: HashSet<&str> = state
        .discord()
        .favorites
        .iter()
        .filter(|entry| entry.reference)
        .map(|entry| entry.id.as_str())
        .collect();
    let is_saved = |room: &str| {
        icebreak_model::ids::split_room(room).is_some_and(|(_, id)| saved.contains(id))
    };
    let (unread, mentions) = state
        .rooms
        .iter()
        .filter(|room| {
            !room.locked
                && !room.request
                && (is_saved(&room.id) || room.parent.as_deref().is_some_and(is_saved))
        })
        .fold((false, 0), |(unread, mentions), room| {
            (
                unread
                    || room.mentions > 0
                    || (room.unread > 0 && !room.muted && !(room.voice && !room.direct)),
                mentions + room.mentions,
            )
        });
    Item {
        selected: state.navigation == Navigation::Favorites,
        unread: unread && !state.discord().favorites_muted,
        mentions,
        ..Item::new(FAVORITES, tr("Favorites"), Kind::Favorites)
    }
}

/// The rail's width, which the compact layout's channel list shares Home with.
pub const WIDTH: f32 = 72.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initials_make_three_letters_at_most() {
        assert_eq!(server_initials("Co-op crew"), "Cc");
        assert_eq!(server_initials("a b c d"), "abc");
        assert_eq!(server_initials(""), "?");
    }
}
