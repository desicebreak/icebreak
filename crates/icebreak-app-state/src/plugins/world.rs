//! What the application knows, kept where the bridge answers a guest's reads
//! from.
//!
//! A host call is answered in the bridge's own task, which is not the thread
//! that holds the application's state, so the few facts a read needs are
//! published here as they change: the account's own name, the lists, the open
//! room's timeline and its members. Publishing is an `Arc` clone or a short
//! `String`, never a copy of a timeline, and it happens only when the
//! application's own counters say something changed — see
//! `Application::plugins_sync_world`. With no plugin enabled nothing is
//! published at all.
//!
//! The answers are built here rather than in `bridge`, so the bridge's match
//! stays one line per method; each is capped by
//! [`icebreak_plugin_api::frame::MAX_FRAME`], because one answer is one frame,
//! and a plugin asking for a thousand messages is told what it got rather than
//! cut off mid-frame.
//!
//! What a read may say is decided by what the application already knew for the
//! interface: the account, the rooms it lists, the room on screen and the
//! people in it. Nothing here asks a network for anything, and no answer
//! carries a token.

use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use icebreak_plugin_api::call::{AccountView, AppInfo, MemberView};
use icebreak_plugin_api::event::{MessageView, PersonView, RoomView};
use icebreak_plugin_api::frame::MAX_FRAME;

use icebreak_model::chat::{ChatMember, ChatMessage, ChatRoom};
pub use icebreak_plugin_types::web_avatar;

use icebreak_plugins::bridge::world::MemberAnswer;
/// The room an id names, as the room list answers it.
///
/// One answer carries at most this much: the frame's cap minus the room the
/// answer's own object takes, so a list of long names still fits in one frame.
const ANSWER_BYTES: usize = MAX_FRAME - 4096;

/// The most rooms one `rooms.list` answers with, whatever it asks for.
pub const MAX_ROOMS: usize = 200;

/// The most messages one `messages.history` answers with.
pub const MAX_MESSAGES: usize = 100;

/// The size of one item of an answer, as JSON, plus the comma after it.
///
/// The answer is serialized once, where it is written to the guest, so measuring
/// it here must not build a copy of every item to throw away.
fn json_len(value: &impl serde::Serialize) -> usize {
    // A value that can't be serialized can't be written either, and measures as
    // nothing, which only makes the cap optimistic by one item's worth.
    icebreak_plugins_store::store::json_bytes(value).map_or(0, |bytes| bytes as usize + 1)
}

/// The picture store as Icebreak keeps it: the disk cache of the network
/// that keeps one (Discord's), as `icebreak_model::kept` finds it, which
/// holds what a conversation, a member list or a profile has already shown.
/// It is read and never filled: a URL the store doesn't hold is a miss
/// and not a request, because asking Discord for it would be a fetch the
/// network gate never saw.
pub struct Disk;

impl icebreak_plugins_store::media::Pictures for Disk {
    fn bytes(&self, url: &str) -> Option<Vec<u8>> {
        use std::io::Read;
        let kept = icebreak_model::kept::kept_picture(url)?;
        let mut reader = kept.open().ok()?;
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }
}

/// The account, as `account.me` answers it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Me {
    pub id: String,
    pub name: String,
    pub username: Option<String>,
    pub avatar: Option<String>,
    pub status: Option<String>,
    pub trusted: bool,
}

/// The open room's timeline, as the application last showed it.
struct Timeline {
    room: String,
    /// Shared with the application's own state, so publishing one costs a
    /// count and answers a page without a copy.
    items: Arc<Vec<Arc<ChatMessage>>>,
}

/// The open room's member list.
struct Members {
    room: String,
    people: Arc<Vec<ChatMember>>,
}

#[derive(Default)]
struct Held {
    me: Option<Me>,
    version: String,
    /// `light` or `dark`, once the interface said.
    theme: Option<&'static str>,
    /// The list generation the rooms were published at, as
    /// [`crate::AppState::list_changes`] counts it.
    lists: Option<u64>,
    /// The rooms as the sidebar lists them, translated once per change rather
    /// than per answer.
    rooms: Arc<Vec<RoomView>>,
    selected: Option<String>,
    timeline: Option<Timeline>,
    members: Option<Members>,
    /// The call, as `voice.state` answers it; `voice_published` says whether
    /// anything was published yet, so the first sync after a plugin is turned
    /// on in a call publishes it.
    voice: Option<icebreak_plugin_api::call::VoiceView>,
    voice_published: bool,
    /// The friends, by Discord user id, for `people.get`, at the
    /// `people_changes` they were published at.
    friends: Option<(u64, Arc<Vec<PersonView>>)>,
}

/// What the bridge answers a guest's reads from.
#[derive(Default)]
pub struct World {
    held: RwLock<Held>,
}

impl World {
    /// A world with the version this Icebreak is, which never changes.
    pub fn new(version: impl Into<String>) -> Self {
        World {
            held: RwLock::new(Held {
                version: version.into(),
                ..Held::default()
            }),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Held> {
        self.held.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// The account, or nothing while nobody is signed in.
    ///
    /// Compared before it is kept, because this runs on every event the
    /// application handles: an account that hasn't changed costs five string
    /// comparisons and no copy.
    pub fn publish_account(
        &self,
        id: Option<&str>,
        name: Option<&str>,
        username: Option<&str>,
        avatar: Option<&str>,
        status: Option<&str>,
        trusted: bool,
    ) {
        {
            let held = self.read();
            let same = match (&held.me, id) {
                (None, None) => true,
                (Some(me), Some(id)) => {
                    me.id == id
                        && me.name == name.unwrap_or_default()
                        && me.username.as_deref() == username
                        && me.avatar.as_deref() == avatar
                        && me.status.as_deref() == status
                        && me.trusted == trusted
                }
                _ => false,
            };
            if same {
                return;
            }
        }
        let me = id.map(|id| Me {
            id: id.to_owned(),
            name: name.unwrap_or_default().to_owned(),
            username: username.map(str::to_owned),
            avatar: avatar.map(str::to_owned),
            status: status.map(str::to_owned),
            trusted,
        });
        self.held.write().unwrap_or_else(PoisonError::into_inner).me = me;
    }

    /// Whether the interface's theme is dark, which `app.theme_mode` answers.
    pub fn publish_theme(&self, dark: bool) {
        let theme = Some(if dark { "dark" } else { "light" });
        if self.read().theme == theme {
            return;
        }
        self.held
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .theme = theme;
    }

    /// The list generation the rooms were published at, so the application
    /// translates them only when they changed.
    pub fn lists(&self) -> Option<u64> {
        self.read().lists
    }

    /// The lists, at the generation `changes` counts. The application builds
    /// them only when [`World::lists`] says they moved.
    pub fn publish_lists(&self, changes: u64, rooms: Vec<RoomView>) {
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        held.rooms = Arc::new(rooms);
        held.lists = Some(changes);
    }

    /// The generation of the friends published last.
    pub fn friends_at(&self) -> Option<u64> {
        self.read().friends.as_ref().map(|(at, _)| *at)
    }

    /// The friends list, for `people.get` to answer about a friend who isn't
    /// in the open room.
    pub fn publish_friends(&self, at: u64, friends: Vec<PersonView>) {
        self.held
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .friends = Some((at, Arc::new(friends)));
    }

    /// The open room, by the id the sidebar gives it.
    pub fn publish_selected(&self, selected: Option<&str>) {
        {
            let held = self.read();
            if held.selected.as_deref() == selected {
                return;
            }
        }
        self.held
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .selected = selected.map(str::to_owned);
    }

    /// The open room's timeline, which is the only one the application keeps.
    pub fn publish_timeline(&self, room: &str, items: &Arc<Vec<Arc<ChatMessage>>>) {
        {
            let held = self.read();
            let same = held
                .timeline
                .as_ref()
                .is_some_and(|held| held.room == room && Arc::ptr_eq(&held.items, items));
            if same {
                return;
            }
        }
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        held.timeline = Some(Timeline {
            room: room.to_owned(),
            items: Arc::clone(items),
        });
    }

    /// The call this account is in, or none.
    pub fn publish_voice(&self, voice: Option<icebreak_plugin_api::call::VoiceView>) {
        {
            let held = self.read();
            if held.voice_published && held.voice == voice {
                return;
            }
        }
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        held.voice = voice;
        held.voice_published = true;
    }

    /// Whether the call was published since this world was made.
    pub fn voice_published(&self) -> bool {
        self.read().voice_published
    }

    /// The open room's members.
    pub fn publish_members(&self, room: &str, people: &Arc<Vec<ChatMember>>) {
        {
            let held = self.read();
            let same = held
                .members
                .as_ref()
                .is_some_and(|held| held.room == room && Arc::ptr_eq(&held.people, people));
            if same {
                return;
            }
        }
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        held.members = Some(Members {
            room: room.to_owned(),
            people: Arc::clone(people),
        });
    }

    /// `app.version`, `app.locale` and `app.theme_mode`.
    ///
    /// Icebreak has one language and one window, so all three name the same
    /// answer. The language is the system's: Icebreak reads `LC_ALL`, then
    /// `LANG`, and answers `en-GB` when neither says, which is what it shows.
    pub fn app(&self) -> AppInfo {
        let held = self.read();
        AppInfo {
            version: held.version.clone(),
            locale: system_locale(),
            theme_mode: held.theme.unwrap_or("dark").to_owned(),
            time_zone: system_time_zone(),
            utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60,
        }
    }

    /// `account.me`.
    pub fn me(&self) -> Option<AccountView> {
        let held = self.read();
        held.me.as_ref().map(|me| AccountView {
            id: me.id.clone(),
            name: me.name.clone(),
            username: me.username.clone(),
            avatar: me.avatar.clone(),
            status: me.status.clone(),
            trusted: me.trusted,
        })
    }

    /// `rooms.selected`.
    pub fn selected(&self) -> Option<RoomView> {
        let held = self.read();
        let selected = held.selected.as_deref()?;
        held.rooms.iter().find(|room| room.id == selected).cloned()
    }

    /// `rooms.get`: a room the sidebar lists, or a Discord category one of
    /// them is listed under.
    pub fn room(&self, id: &str) -> Option<RoomView> {
        let held = self.read();
        held.rooms
            .iter()
            .find(|room| room.id == id)
            .cloned()
            .or_else(|| {
                held.rooms
                    .iter()
                    .find(|room| room.category_id.as_deref() == Some(id))
                    .map(|under| category_view(id, under))
            })
    }

    /// `rooms.list`, in the order the sidebar lists them, cut to `limit` and to
    /// one frame.
    pub fn rooms(&self, limit: Option<usize>, allows: &dyn Fn(&str) -> bool) -> Vec<RoomView> {
        let held = self.read();
        let most = limit.unwrap_or(MAX_ROOMS).min(MAX_ROOMS);
        let mut out = Vec::new();
        let mut bytes = 2;
        for room in held
            .rooms
            .iter()
            .filter(|room| allows(room.network.id()))
            .take(most)
        {
            let size = json_len(room);
            if bytes + size > ANSWER_BYTES {
                break;
            }
            bytes += size;
            out.push(room.clone());
        }
        out
    }

    /// `messages.get`: one message of the open room.
    pub fn message(&self, room: &str, id: &str) -> Option<MessageView> {
        let held = self.read();
        let timeline = held.timeline.as_ref().filter(|held| held.room == room)?;
        // As the timeline names it, or by the bare Discord id an older build
        // gave.
        // By the id every surface sends (`d:<id>`), a bare Discord id an older
        // build gave, or the `n:` row id an own message sent this session kept.
        let item = crate::state::plugins::calls::message_item(room, id);
        timeline
            .items
            .iter()
            .find(|message| message.item == item || message.id == id || message.id == item)
            .map(|message| message_view(message, room))
    }

    /// `messages.history`: a page of the open room's timeline, oldest first, as
    /// the timeline orders it. `before` names the message to stop at, and the
    /// newest page is what the room has when it's absent.
    ///
    /// `None` when the room isn't the one on screen: the application keeps one
    /// timeline, and answering for another room would be inventing one.
    pub fn history(
        &self,
        room: &str,
        before: Option<&str>,
        limit: Option<usize>,
    ) -> Option<Vec<MessageView>> {
        let held = self.read();
        let timeline = held.timeline.as_ref().filter(|held| held.room == room)?;
        let end = match before {
            Some(before) => {
                let item = crate::state::plugins::calls::message_item(room, before);
                timeline
                    .items
                    .iter()
                    .position(|message| {
                        message.item == item || message.id == before || message.id == item
                    })
                    .unwrap_or(timeline.items.len())
            }
            None => timeline.items.len(),
        };
        let most = limit.unwrap_or(MAX_MESSAGES).min(MAX_MESSAGES);
        let mut out: Vec<MessageView> = Vec::new();
        let mut bytes = 2;
        for message in timeline.items[..end].iter().rev().take(most) {
            let message = message_view(message, room);
            let size = json_len(&message);
            if bytes + size > ANSWER_BYTES {
                break;
            }
            bytes += size;
            out.push(message);
        }
        out.reverse();
        Some(out)
    }

    /// `people.get`: the account itself, one of the open room's members, a
    /// friend, or nobody. A person by any shape a plugin kept of their id
    /// (`discord:<id>`, `<@id>`), and the account by the word `Discord` an
    /// older build gave as its id.
    pub fn person(&self, id: &str) -> Option<PersonView> {
        let id = icebreak_plugin_api::shapes::person(id);
        let held = self.read();
        if let Some(me) = held
            .me
            .as_ref()
            .filter(|me| me.id == id || id == OLD_ACCOUNT)
        {
            return Some(PersonView {
                id: me.id.clone(),
                name: me.name.clone(),
                display_name: me.username.clone(),
                own: true,
                bot: false,
                avatar: web_avatar(me.avatar.as_deref()),
            });
        }
        let member = held.members.as_ref().and_then(|members| {
            members
                .people
                .iter()
                .find(|member| member.id == id)
                .map(person)
        });
        member.or_else(|| {
            let (_, friends) = held.friends.as_ref()?;
            friends.iter().find(|friend| friend.id == id).cloned()
        })
    }

    /// `people.member`: one person as one server sees them.
    ///
    /// Only the conversation on screen has its members in memory, so a question
    /// about any other server is [`Members::NotOpen`]: the caller can say which
    /// one it would have to be.
    pub fn member(&self, server: &str, id: &str) -> MemberAnswer {
        let (server, id) = (
            icebreak_plugin_api::shapes::server(server),
            icebreak_plugin_api::shapes::person(id),
        );
        let held = self.read();
        let Some(members) = held.members.as_ref() else {
            return MemberAnswer::NotOpen;
        };
        if room_server(&members.room).as_deref() != Some(server) {
            return MemberAnswer::NotOpen;
        }
        MemberAnswer::Open(
            members
                .people
                .iter()
                .find(|member| member.id == id)
                .map(|member| MemberView {
                    person: person(member),
                    server: room_server(&members.room),
                    roles: member.roles.iter().cloned().collect(),
                    presence: member
                        .presence
                        .map(|around| crate::plugins::presence::name(around).to_owned()),
                    colour: member.color,
                    activity: member.activity.clone(),
                    timed_out_until: member.timed_out_until,
                }),
        )
    }
}

mod answers;
#[cfg(test)]
mod tests;
mod views;

pub use views::*;
