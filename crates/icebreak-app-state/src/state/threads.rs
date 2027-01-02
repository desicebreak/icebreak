//! A Discord channel's list of its threads, as its header's Threads button
//! (the behaviour is in the conversation area; this file holds the types)
use icebreak_model::capability::Capability;

use super::*;
use icebreak_model::chat::ListedThread;
use icebreak_model::chat::{MAX_FILES, Refusal, Staged};

/// How many archived threads a page holds, as Discord's client asks.
pub const THREAD_PAGE: u32 = 25;

/// The longest a thread's name may be, in characters.
pub const THREAD_NAME_LIMIT: usize = 100;
/// How long a name Discord's client makes from a message may grow before
/// it's cut.
pub const DEFAULT_NAME: usize = 40;

/// Where in Discord's client a thread starts, which it tells Discord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadFrom {
    /// A message's menu.
    Message,
    /// The list of threads' Create button, or its empty list's.
    List,
    ListEmpty,
    /// The composer's + menu.
    PlusButton,
}

impl ThreadFrom {
    pub fn location(self) -> &'static str {
        match self {
            Self::Message => "Message",
            Self::List => "Thread Browser Toolbar",
            Self::ListEmpty => "Thread Browser Empty State",
            Self::PlusButton => "Plus Button",
        }
    }
}

/// Discord's "New Thread" form, while it's open beside its channel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewThread {
    /// The channel's room id.
    pub room: String,
    /// The message it starts from, by item, if any.
    pub message: Option<String>,
    pub name: String,
    /// What an empty name becomes: one made from the message, as Discord's
    /// client makes it; empty without one, when a name is required.
    pub default_name: String,
    /// The first message, which Icebreak sends once the thread opens, and
    /// the files that go with it, which Discord's form takes as its
    /// channel's composer does.
    pub body: String,
    pub files: Vec<Staged>,
    pub private: bool,
    /// The form offers a private thread, and offers only that.
    pub can_private: bool,
    pub only_private: bool,
    pub starting: bool,
    pub error: Option<String>,
    /// Closing it asks first, as something was written.
    pub leaving: bool,
    pub location: &'static str,
}

/// A channel's list of its threads, while it's open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadList {
    /// The channel's room id.
    pub room: String,
    /// The tags a forum's posts are filtered by, in the order picked;
    /// empty for all of them.
    pub tags: Vec<String>,
    /// A post must have all of them rather than some, as the forum's tag
    /// setting says.
    pub match_all: bool,
    /// The archived threads loaded, in Discord's order.
    pub archived: Vec<ListedThread>,
    /// Discord has more archived threads after them.
    pub more: bool,
    /// Where the next page starts.
    pub next: u32,
    /// A page is on its way.
    pub loading: bool,
    pub error: Option<String>,
    /// A search of the threads' names, while it shows.
    pub search: Option<ThreadSearch>,
}

/// A search of a channel's threads by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadSearch {
    pub query: String,
    /// What it found, in Discord's order, or why it failed; `None` while
    /// it's on its way.
    pub found: Option<Result<Vec<ListedThread>, String>>,
}

impl ThreadList {
    /// A list of a channel's threads, by room id, that loads its archived
    /// ones with `archived`, from the first page.
    pub fn open(room: String, archived: bool) -> (Self, Vec<Effect>) {
        Self::open_forum(room, archived, false)
    }

    /// As [`Self::open`], for a forum whose tags match as `match_all` says.
    pub fn open_forum(room: String, archived: bool, match_all: bool) -> (Self, Vec<Effect>) {
        let list = Self {
            room,
            match_all,
            loading: archived,
            ..Self::default()
        };
        let effects = match archived {
            true => vec![list.ask(None, 0)],
            false => vec![],
        };
        (list, effects)
    }

    /// Asks for a page of threads with the tags picked.
    pub fn ask(&self, query: Option<String>, offset: u32) -> Effect {
        Effect::Backend(Command::Room(RoomCommand::Threads {
            room: self.room.clone(),
            query,
            tags: self.tags.clone(),
            match_all: self.match_all,
            offset,
        }))
    }

    /// Loads the archived threads again from the first page, and the search
    /// that shows, as the tags picked change.
    pub fn reload(&mut self, archived: bool) -> Vec<Effect> {
        self.archived.clear();
        self.more = false;
        self.next = 0;
        self.error = None;
        self.loading = archived;
        let mut effects = Vec::new();
        if archived {
            effects.push(self.ask(None, 0));
        }
        if let Some(search) = self.search.as_mut() {
            search.found = None;
            let query = search.query.clone();
            effects.push(self.ask(Some(query), 0));
        }
        effects
    }

    /// Searches the threads' names; an empty query shows the list again.
    pub fn search(&mut self, query: String) -> Vec<Effect> {
        let query = query.trim().to_owned();
        if query.is_empty() {
            self.search = None;
            return vec![];
        }
        self.search = Some(ThreadSearch {
            query: query.clone(),
            found: None,
        });
        vec![self.ask(Some(query), 0)]
    }

    /// Loads the next page of archived threads, unless one is on its way,
    /// there are no more, or a search shows.
    pub fn more(&mut self) -> Vec<Effect> {
        if !self.more || self.loading || self.search.is_some() {
            return vec![];
        }
        self.loading = true;
        self.error = None;
        vec![self.ask(None, self.next)]
    }

    /// Takes a page, if it's the one asked for, with the tags picked now.
    pub fn came(
        &mut self,
        query: Option<String>,
        tags: &[String],
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
    ) {
        if self.tags != tags {
            return;
        }
        match query {
            Some(query) => {
                if let Some(search) = self.search.as_mut().filter(|search| search.query == query) {
                    search.found = Some(result.map(|(threads, _)| threads));
                }
            }
            None if self.loading && self.next == offset => {
                self.loading = false;
                match result {
                    Ok((threads, more)) => {
                        for thread in threads {
                            if !self.archived.iter().any(|known| known.room == thread.room) {
                                self.archived.push(thread);
                            }
                        }
                        self.more = more;
                        self.next = offset + THREAD_PAGE;
                    }
                    Err(error) => self.error = Some(error),
                }
            }
            None => {}
        }
    }
}

/// What a list of threads shows, as Discord's client groups it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ThreadSections {
    /// Active threads this account is in, then the other active ones, each
    /// with the newest message first.
    pub joined: Vec<ListedThread>,
    pub other: Vec<ListedThread>,
    /// Archived threads, the newest message first.
    pub older: Vec<ListedThread>,
}

impl ThreadSections {
    pub fn is_empty(&self) -> bool {
        self.joined.is_empty() && self.other.is_empty() && self.older.is_empty()
    }
}

impl AppState {
    /// The channel whose threads the header's Threads button lists: the
    /// open Discord server text or announcement channel, or the channel of
    /// the open thread; not a forum.
    pub fn threads_channel(&self) -> Option<&str> {
        let room = self.conversation_that(|can| can.contains(Capability::Threads))?;
        if room.direct || room.voice || !self.discord().online {
            return None;
        }
        let channel = room.parent.as_deref().unwrap_or(&room.id);
        // A forum's posts show in it, and its posts have no threads.
        let forum = room.forum
            || self
                .rooms
                .iter()
                .any(|listed| listed.id == channel && listed.forum);
        (!forum).then_some(channel)
    }

    /// The list of threads on screen.
    pub fn thread_list(&self) -> Option<&ThreadList> {
        // Asked at every frame, and the channel takes a walk of the rooms.
        let list = self.threads.as_ref()?;
        (self.threads_channel()? == list.room).then_some(list)
    }

    /// The "New Thread" form beside the open channel.
    pub fn new_thread(&self) -> Option<&NewThread> {
        self.new_thread
            .as_ref()
            .filter(|form| self.selected.as_ref() == Some(&form.room))
    }

    /// The channel the form starts a thread of, as it lists.
    pub fn first_room(&self) -> Option<&ChatRoom> {
        let form = self.new_thread()?;
        self.rooms
            .iter()
            .map(Arc::as_ref)
            .find(|room| room.id == form.room)
    }

    /// How large a file the form's first message takes: its channel's
    /// limit, which its threads share.
    pub fn first_upload_limit(&self) -> u64 {
        self.first_room().map_or(0, |room| room.upload_limit)
    }

    /// Whether files can be added to the form's first message.
    pub fn can_attach_first(&self) -> bool {
        self.new_thread().is_some_and(|form| {
            !form.starting
                && !self.preview
                && self.first_room().is_some_and(|room| room.can_attach)
                && form.files.len() < MAX_FILES
        })
    }

    /// Whether the form's files can be marked as spoilers.
    pub fn can_mark_first_spoilers(&self) -> bool {
        self.first_room()
            .is_some_and(|room| room.capabilities.contains(Capability::Spoilers))
    }

    /// Why files dropped on the form can't go with its first message, if
    /// they can't.
    pub fn first_drop_refusal(&self, paths: &[PathBuf]) -> Option<Refusal> {
        let staged = self.new_thread().map_or(0, |form| form.files.len());
        Refusal::of(paths, staged, self.first_upload_limit())
    }
}
