//! A Discord channel's list of its threads, as its header's Threads button
//! opens it in Discord's client: the active threads this account is in,
//! the other active ones, then older, archived ones, a page at a time, or
//! the threads a search of their names finds. The active ones are the
//! server's, as its snapshot shares them; only the archived pages and a
//! search's results are kept, and only while the list is open.
//!
//! Starting a thread, from a message's menu, the list or the composer's
//! menu, opens Discord's "New Thread" form beside the channel, in place of
//! its member list: a name, whether it's private, and the first message,
//! which Icebreak sends once the thread opens beside the channel.
use icebreak_model::capability::Capability;

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::threads::{
    DEFAULT_NAME, NewThread, THREAD_NAME_LIMIT, ThreadFrom, ThreadList, ThreadSections,
};
use icebreak_model::chat::ListedThread;
use icebreak_model::chat::{Permission, PostStarters};

/// What the window asks of this area.
pub trait ThreadsQueries {
    /// The list of threads on screen, by section: the active ones from the
    /// server as its snapshot shares it, the archived ones Discord gave
    /// with those the snapshot knows were archived since, as Discord's
    /// client merges them. `None` while no list shows.
    fn thread_sections(&self) -> Option<ThreadSections>;
    /// Which threads this account may start in a Discord server's text or
    /// announcement channel, by room id, as Discord's client decides:
    /// public ones with Create Public Threads and Read Message History,
    /// private ones with Create Private Threads, in a text channel only.
    fn thread_starts(&self, room: &str) -> (bool, bool);
    /// Whether a thread can start from the open channel's messages, which
    /// their menus offer.
    fn can_start_threads(&self) -> bool;
}

#[doc(hidden)]
pub trait ThreadsActions {
    fn show_threads(&mut self, shown: bool) -> Vec<Effect>;
    /// Closes the list of threads, which forgets what it found.
    fn close_threads(&mut self) -> Vec<Effect>;
    /// Searches the threads' names, as Enter in the list's search does; an
    /// empty query shows the list again.
    fn search_threads(&mut self, query: String) -> Vec<Effect>;
    /// Loads the next page of archived threads, as the list does when
    /// scrolled near its end.
    fn more_threads(&mut self) -> Vec<Effect>;
    /// Takes a page for the list on screen, or for the forum, if it's the
    /// one it asked for.
    fn threads_came(
        &mut self,
        room: String,
        query: Option<String>,
        tags: Vec<String>,
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
        starters: PostStarters,
    ) -> Vec<Effect>;
    /// A list's threads by section, as [`Self::thread_sections`] gives
    /// them.
    fn sections(&self, list: &ThreadList) -> ThreadSections;
    /// Opens the "New Thread" form beside a channel: the open one, or for
    /// the list of threads, its channel, which opens if a thread of it
    /// shows. From a message, by item, it's a public thread named after it
    /// unless named; otherwise it needs a name, and may be private. The
    /// channel composer's text moves into the form's first message.
    fn open_new_thread(&mut self, message: Option<String>, from: ThreadFrom) -> Vec<Effect>;
    /// Writes the form's name, as a single line of at most
    /// [`THREAD_NAME_LIMIT`] characters, or its first message.
    fn write_new_thread(&mut self, name: Option<String>, body: Option<String>);
    /// Adds files to the form's first message, saying why any can't go:
    /// as large as its channel takes, a thread's being the same.
    fn stage_first(&mut self, paths: Vec<PathBuf>);
    /// Takes the file at `index` out of the form's first message.
    fn unstage_first(&mut self, index: usize);
    /// Marks the file at `index` of the form's first message as a
    /// spoiler, or not.
    fn toggle_first_spoiler(&mut self, index: usize);
    fn set_thread_private(&mut self, private: bool);
    /// Starts the thread the form describes, as its Create Thread does,
    /// unless it lacks a name or a first message.
    fn create_thread(&mut self) -> Vec<Effect>;
    /// Closes the form, as its close button does, asking first when
    /// something was written in it; with `sure`, closes it anyway.
    fn close_new_thread(&mut self, sure: bool);
    /// The thread started: it opens beside its channel, now if it lists,
    /// as Discord tells of it before answering, else once it does; the
    /// form's first message goes into it once its timeline has come.
    fn thread_started(&mut self, room: String, result: Result<String, String>) -> Vec<Effect>;
}

trait ThreadsHelpers {
    /// The threads of a channel, by room id, that the server's snapshot
    /// knows and this account may see.
    fn known_threads(&self, room: &str) -> Vec<ListedThread>;
}

/// The name Discord's client gives a thread started from a message whose
/// name was left empty: its embed's title, else the first line of its
/// text, each cut near 40 characters, else "Thread".
pub fn default_thread_name(message: &ChatMessage) -> String {
    let cut = |text: &str| -> String {
        if text.chars().count() <= DEFAULT_NAME {
            return text.to_owned();
        }
        // Whole words while they fit, else the first characters.
        let mut name = String::new();
        for word in text.split_whitespace() {
            let longer = match name.is_empty() {
                true => word.to_owned(),
                false => format!("{name} {word}"),
            };
            if longer.chars().count() > DEFAULT_NAME {
                break;
            }
            name = longer;
        }
        if name.is_empty() {
            name = text.chars().take(DEFAULT_NAME).collect();
        }
        name + "..."
    };
    if let Some(title) = message
        .embeds
        .iter()
        .map(|embed| embed.title.trim())
        .find(|title| !title.is_empty())
    {
        return cut(title);
    }
    let line = message
        .body
        .lines()
        .map(|line| line.trim_start_matches([' ', '#', '-']).trim())
        .find(|line| !line.is_empty());
    line.map_or_else(|| "Thread".to_owned(), cut)
}
impl ThreadsQueries for Application {
    fn thread_sections(&self) -> Option<ThreadSections> {
        Some(self.sections(self.state.thread_list()?))
    }

    fn thread_starts(&self, room: &str) -> (bool, bool) {
        #[cfg(feature = "discord")]
        if let Some((server, Some(channel), _)) = self.discord_place(room)
            && let Some(channel) = server
                .text_channels
                .iter()
                .find(|known| known.id == channel)
        {
            let public = self.may(room, Permission::CreatePublicThreads)
                && self.may(room, Permission::ReadHistory);
            let private = !channel.announcement && self.may(room, Permission::CreatePrivateThreads);
            return (public, private);
        }
        let _ = room;
        (false, false)
    }

    fn can_start_threads(&self) -> bool {
        self.state.discord_online
            && self
                .state
                .conversation_that(|can| can.contains(Capability::Threads))
                .is_some_and(|room| !room.direct && !room.voice && room.parent.is_none())
            && self
                .state
                .selected
                .as_deref()
                .is_some_and(|room| self.thread_starts(room).0)
    }
}

impl ThreadsActions for Application {
    fn show_threads(&mut self, shown: bool) -> Vec<Effect> {
        let mut effects = self.close_threads();
        let Some(room) = self
            .state
            .threads_channel()
            .filter(|_| shown)
            .map(str::to_owned)
        else {
            return effects;
        };
        self.state.pins = None;
        self.state.add_people = None;
        self.state.group_edit = None;
        // Without its history, Discord's client lists only the active ones.
        let archived = self.may(&room, Permission::ReadHistory);
        let (list, asked) = ThreadList::open(room, archived);
        self.state.threads = Some(list);
        effects.extend(asked);
        effects
    }

    fn close_threads(&mut self) -> Vec<Effect> {
        match self.state.threads.take() {
            Some(_) => vec![Effect::Backend(Command::Discord(
                DiscordCommand::CloseThreads,
            ))],
            None => vec![],
        }
    }

    fn search_threads(&mut self, query: String) -> Vec<Effect> {
        self.state
            .threads
            .as_mut()
            .map_or_else(Vec::new, |list| list.search(query))
    }

    fn more_threads(&mut self) -> Vec<Effect> {
        self.state
            .threads
            .as_mut()
            .map_or_else(Vec::new, ThreadList::more)
    }

    fn threads_came(
        &mut self,
        room: String,
        query: Option<String>,
        tags: Vec<String>,
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
        starters: PostStarters,
    ) -> Vec<Effect> {
        if let Some(list) = self.state.threads.as_mut().filter(|list| list.room == room) {
            list.came(query, &tags, offset, result);
            return vec![];
        }
        self.forum_page_came(room, query, &tags, offset, result, starters)
    }

    fn sections(&self, list: &ThreadList) -> ThreadSections {
        let mut sections = ThreadSections::default();
        let known = self.known_threads(&list.room);
        // Loaded pages reach back to the oldest of them; those the server
        // knows were archived after it join them. Until the first page
        // answers, none do, so they don't show and vanish again.
        let reach = match (list.next, list.more) {
            (0, _) => None,
            (_, true) => list.archived.iter().map(|thread| thread.last).min(),
            (_, false) => Some(0),
        };
        for thread in &known {
            let section = match (thread.archived, thread.joined) {
                (false, true) => &mut sections.joined,
                (false, false) => &mut sections.other,
                (true, _) if reach.is_some_and(|reach| thread.last >= reach) => &mut sections.older,
                (true, _) => continue,
            };
            section.push(thread.clone());
        }
        for thread in &list.archived {
            if !known.iter().any(|known| known.room == thread.room) {
                sections.older.push(thread.clone());
            }
        }
        for section in [
            &mut sections.joined,
            &mut sections.other,
            &mut sections.older,
        ] {
            section.sort_by_key(|thread| std::cmp::Reverse(thread.last));
        }
        sections
    }

    fn open_new_thread(&mut self, message: Option<String>, from: ThreadFrom) -> Vec<Effect> {
        let room = match from {
            ThreadFrom::List | ThreadFrom::ListEmpty => {
                self.state.thread_list().map(|list| list.room.clone())
            }
            ThreadFrom::Message | ThreadFrom::PlusButton => self
                .state
                .selected_room()
                .filter(|room| room.parent.is_none())
                .map(|room| room.id.clone()),
        };
        let Some(room) = room.filter(|_| self.state.discord_online) else {
            return vec![];
        };
        let (public, private) = self.thread_starts(&room);
        let default_name = match &message {
            Some(item) => match self.state.messages.iter().find(|known| &known.item == item) {
                Some(found) if public && item.starts_with("d:") => default_thread_name(found),
                _ => return vec![],
            },
            None if public || private => String::new(),
            None => return vec![],
        };
        let mut effects = self.close_threads();
        if self.state.selected.as_ref() != Some(&room) {
            effects.extend(self.open(room.clone(), false));
        }
        effects.extend(self.close_aside());
        let mut body = String::new();
        if let Some(draft) = self
            .state
            .drafts
            .remove(&room)
            .filter(|draft| !draft.is_empty())
        {
            body = draft;
            effects.push(Effect::Backend(Command::SaveDraft {
                room: room.clone(),
                body: String::new(),
            }));
        }
        let only_private = message.is_none() && private && !public;
        self.state.new_thread = Some(NewThread {
            room,
            can_private: message.is_none() && private,
            only_private,
            private: only_private,
            message,
            default_name,
            body,
            location: from.location(),
            ..NewThread::default()
        });
        effects
    }

    fn write_new_thread(&mut self, name: Option<String>, body: Option<String>) {
        let Some(form) = self.state.new_thread.as_mut().filter(|form| !form.starting) else {
            return;
        };
        if let Some(name) = name {
            form.name = name
                .replace(['\n', '\r'], " ")
                .chars()
                .take(THREAD_NAME_LIMIT)
                .collect();
        }
        if let Some(body) = body {
            form.body = body;
        }
        form.error = None;
    }

    fn stage_first(&mut self, paths: Vec<PathBuf>) {
        if !self.state.first_room().is_some_and(|room| room.can_attach) {
            return;
        }
        let limit = self.state.first_upload_limit();
        let Some(form) = self.state.new_thread.as_mut().filter(|form| !form.starting) else {
            return;
        };
        if paths.is_empty() || self.state.preview {
            return;
        }
        self.state.notice = super::compose::stage_files(&mut form.files, paths, limit);
    }

    fn unstage_first(&mut self, index: usize) {
        if let Some(form) = self.state.new_thread.as_mut().filter(|form| !form.starting)
            && index < form.files.len()
        {
            form.files.remove(index);
        }
    }

    fn toggle_first_spoiler(&mut self, index: usize) {
        if !self.state.can_mark_first_spoilers() {
            return;
        }
        if let Some(file) = self
            .state
            .new_thread
            .as_mut()
            .filter(|form| !form.starting)
            .and_then(|form| form.files.get_mut(index))
        {
            file.spoiler = !file.spoiler;
        }
    }

    fn set_thread_private(&mut self, private: bool) {
        if let Some(form) = self
            .state
            .new_thread
            .as_mut()
            .filter(|form| form.can_private && !form.only_private && !form.starting)
        {
            form.private = private;
        }
    }

    fn create_thread(&mut self) -> Vec<Effect> {
        let Some(form) = self.state.new_thread.as_mut().filter(|form| !form.starting) else {
            return vec![];
        };
        let name = match form.name.trim() {
            "" => form.default_name.clone(),
            name => name.to_owned(),
        };
        if name.is_empty() {
            form.error = Some("Thread Name is required".into());
            return vec![];
        }
        // Files alone make a message, as in Discord's form.
        if !form.files.is_empty()
            && !self
                .state
                .rooms
                .iter()
                .any(|room| room.id == form.room && room.can_attach)
        {
            form.error = Some("You don't have permission to attach files here.".into());
            return vec![];
        }
        if form.body.trim().is_empty() && form.files.is_empty() {
            form.error = Some("Starter Message is required".into());
            return vec![];
        }
        form.starting = true;
        form.error = None;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::StartThread {
                room: form.room.clone(),
                message: form.message.clone(),
                name,
                private: form.private,
                location: form.location,
            },
        ))]
    }

    fn close_new_thread(&mut self, sure: bool) {
        let Some(form) = self.state.new_thread.as_mut().filter(|form| !form.starting) else {
            return;
        };
        let written =
            !form.name.trim().is_empty() || !form.body.trim().is_empty() || !form.files.is_empty();
        if written && !sure {
            form.leaving = true;
        } else {
            self.state.new_thread = None;
        }
    }

    fn thread_started(&mut self, room: String, result: Result<String, String>) -> Vec<Effect> {
        let Some(form) = self
            .state
            .new_thread
            .as_mut()
            .filter(|form| form.room == room && form.starting)
        else {
            return vec![];
        };
        match result {
            Ok(thread) => {
                let body = std::mem::take(&mut form.body);
                let files = std::mem::take(&mut form.files);
                self.state.new_thread = None;
                self.state.drafts.insert(thread.clone(), body);
                if !files.is_empty() {
                    self.state.staged.insert(thread.clone(), files);
                }
                self.first_message = Some(thread.clone());
                if self.state.rooms.iter().any(|listed| listed.id == thread) {
                    return self.open_aside(thread);
                }
                self.pending_aside = Some(thread);
                vec![]
            }
            Err(error) => {
                form.starting = false;
                form.error = Some(error);
                vec![]
            }
        }
    }
}

impl ThreadsHelpers for Application {
    fn known_threads(&self, room: &str) -> Vec<ListedThread> {
        #[cfg(feature = "discord")]
        if let Some((server, Some(channel), _)) = self.discord_place(room)
            && let Some(snapshot) = &self.discord
        {
            let names = snapshot.names.read();
            return server
                .threads()
                .filter(|thread| {
                    thread.parent.as_deref() == Some(channel)
                        && thread.marks.access != icebreak_discord_proto::ready::Access::Hidden
                })
                .filter_map(|thread| {
                    discord::listed_thread(server, &names, thread.channel, thread.marks)
                })
                .collect();
        }
        let _ = room;
        vec![]
    }
}
