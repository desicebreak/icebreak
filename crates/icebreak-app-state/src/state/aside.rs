//! A Discord thread shown beside the open channel, in place of its member
//! (the behaviour is in the conversation area; this file holds the types)
use icebreak_model::capability::Capability;

use super::*;
use icebreak_model::chat::{MAX_FILES, Refusal, Staged};

/// The thread beside the open channel.
#[derive(Clone, Debug, Default)]
pub struct Aside {
    /// Its room id.
    pub room: String,
    /// Its timeline came.
    pub ready: bool,
    pub messages: Arc<Vec<Arc<ChatMessage>>>,
    pub loading_history: bool,
    /// Its first message is loaded.
    pub history_start: bool,
    pub history_failed: bool,
    /// The message its new ones follow, as [`AppState::seen`] is the
    /// selected room's: the last read when it showed, or the newest its
    /// first messages had.
    pub seen: Option<String>,
    /// A channel or DM a plugin shows beside the open room, which stays while
    /// other rooms show, rather than a thread of the open channel.
    pub split: bool,
}

impl AppState {
    /// The thread beside the open channel, as it lists.
    pub fn aside_room(&self) -> Option<&ChatRoom> {
        let aside = self.aside.as_ref()?;
        self.rooms
            .iter()
            .map(Arc::as_ref)
            .find(|room| room.id == aside.room)
    }

    /// What the composer of the thread beside holds.
    pub fn aside_draft(&self) -> &str {
        self.aside
            .as_ref()
            .and_then(|aside| self.drafts.get(&aside.room))
            .map_or("", String::as_str)
    }

    /// The message the thread beside's composer replies to.
    pub fn aside_compose(&self) -> Option<&Compose> {
        self.compose.get(&self.aside.as_ref()?.room)
    }

    /// The files waiting in the thread beside's composer.
    pub fn aside_staged(&self) -> &[Staged] {
        self.aside
            .as_ref()
            .and_then(|aside| self.staged.get(&aside.room))
            .map_or(&[], Vec::as_slice)
    }

    /// Whether files can be added to the thread beside's next message.
    pub fn aside_can_attach(&self) -> bool {
        self.aside.as_ref().is_some_and(|aside| {
            self.can_write_in(&aside.room)
                && self.aside_room().is_some_and(|room| room.can_attach)
                && !self.preview
                && self.aside_staged().len() < MAX_FILES
        })
    }

    /// Why files dropped on the thread beside can't go with its next
    /// message, if they can't.
    pub fn aside_drop_refusal(&self, paths: &[PathBuf]) -> Option<Refusal> {
        let limit = self.aside_room().map_or(0, |room| room.upload_limit);
        Refusal::of(paths, self.aside_staged().len(), limit)
    }

    /// Whether the thread beside's next files can be marked as spoilers.
    pub fn aside_can_mark_spoilers(&self) -> bool {
        self.aside_room()
            .is_some_and(|room| room.capabilities.contains(Capability::Spoilers))
    }

    /// Whether a listed room can show beside the open one: a channel, thread
    /// or DM whose network shows rooms beside, with messages to show, other
    /// than the open one.
    pub fn can_show_beside(&self, id: &str) -> bool {
        self.selected.as_deref() != Some(id)
            && !self.preview
            && self.rooms.iter().any(|room| {
                room.id == id
                    && room.capabilities.contains(Capability::Beside)
                    && !room.voice
                    && !room.forum
                    && !room.locked
                    && !room.request
            })
    }

    /// Whether a room's timeline is on screen: it's selected, or the thread
    /// beside the open channel.
    pub fn shows_room(&self, room: &str) -> bool {
        self.selected.as_deref() == Some(room)
            || self.aside.as_ref().is_some_and(|aside| aside.room == room)
    }

    /// The room whose timeline shows an item: the thread beside the open
    /// channel, or the selected room.
    pub fn room_of(&self, item: &str) -> Option<&String> {
        match &self.aside {
            Some(aside) if aside.messages.iter().any(|message| message.item == item) => {
                Some(&aside.room)
            }
            _ => self.selected.as_ref(),
        }
    }

    /// Whether this account can write in a room on screen: the selected one
    /// or the thread beside it, once its timeline came.
    pub fn can_write_in(&self, room: &str) -> bool {
        let ready = match &self.aside {
            Some(aside) if aside.room == room => aside.ready,
            _ => self.selected.as_deref() == Some(room) && self.room_ready,
        };
        !self.busy
            && ready
            && self
                .rooms
                .iter()
                .find(|listed| listed.id == room)
                .is_some_and(|listed| self.writable(listed))
    }

    /// What reacting this account may do in a room on screen, once its
    /// timeline came, as [`Self::can_write_in`] asks of writing.
    pub fn reacts_in(&self, room: &str) -> Reacts {
        let ready = match &self.aside {
            Some(aside) if aside.room == room => aside.ready,
            _ => self.selected.as_deref() == Some(room) && self.room_ready,
        };
        match self.rooms.iter().find(|listed| listed.id == room) {
            Some(listed) if ready && !self.busy => self.reactable(listed),
            _ => Reacts::None,
        }
    }

    /// Whether the composer of a room on screen can send what it holds.
    pub fn can_send_in(&self, room: &str) -> bool {
        let draft = self.drafts.get(room).map_or("", String::as_str);
        let staged = self
            .staged
            .get(room)
            .is_some_and(|staged| !staged.is_empty());
        self.can_write_in(room) && self.sending.is_none() && (!draft.trim().is_empty() || staged)
    }
}
