//! A Discord thread shown beside the open channel, in place of its member
//! list, as Discord opens a thread from a message: its timeline, history and
//! composer, beside the selected room's. Expanding it shows it in place of
//! the channel.
//!
//! A plugin may show any Discord channel, thread or DM there the same way
//! (`ui.open_beside`), which stays while the main view goes to other rooms,
//! as the owner's split view does.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::aside::Aside;
use icebreak_protocol::chat::{Direction, History};

#[doc(hidden)]
pub trait AsideActions {
    /// Shows a Discord thread beside the open channel, as clicking its link
    /// in a message does: at once when it's listed, else once Discord gives
    /// it. Anything but a thread opens as itself.
    fn open_aside(&mut self, room: String) -> Vec<Effect>;
    fn show_aside(&mut self, room: String) -> Vec<Effect>;
    /// Shows a Discord channel, thread or DM beside the open room, in place
    /// of what shows there, and keeps it while other rooms show; why not, for
    /// one that can't.
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "only a plugin shows a room beside")
    )]
    fn open_beside(&mut self, room: String) -> Result<Vec<Effect>, String>;
    /// Shows the room beside in the main view and the main view's beside it.
    /// The Discord channels stay open as they change places, so neither loads
    /// again.
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "only a plugin shows a room beside")
    )]
    fn swap_beside(&mut self) -> Result<Vec<Effect>, String>;
    fn close_aside(&mut self) -> Vec<Effect>;
    /// Shows the thread beside the open channel in place of the channel.
    fn expand_aside(&mut self) -> Vec<Effect>;
    /// Loads the page before the oldest message the thread beside shows.
    fn aside_earlier(&mut self) -> Vec<Effect>;
    /// The thread beside shows its newest messages, and reads them.
    fn aside_timeline(&mut self, messages: Vec<Arc<ChatMessage>>) -> Vec<Effect>;
    fn aside_history(&mut self, direction: Direction, history: History);
    /// Reads the thread beside, as the open channel is read while it shows,
    /// unless Mark Unread marked it unread since it opened.
    fn mark_aside_read(&self) -> Vec<Effect>;
    /// Sends what the thread beside's composer holds.
    fn send_aside(&mut self) -> Vec<Effect>;
}

impl AsideActions for Application {
    fn open_aside(&mut self, room: String) -> Vec<Effect> {
        if self.state.selected.as_ref() == Some(&room)
            || self
                .state
                .aside
                .as_ref()
                .is_some_and(|aside| aside.room == room)
        {
            return vec![];
        }
        match self.state.rooms.iter().find(|listed| listed.id == room) {
            Some(listed) if listed.parent.is_some() => self.show_aside(room),
            Some(_) => self.open(room, false),
            None => self.open_thread(room, true),
        }
    }

    fn show_aside(&mut self, room: String) -> Vec<Effect> {
        self.state.new_thread = None;
        self.let_go_unread();
        let seen = self
            .state
            .rooms
            .iter()
            .find(|listed| listed.id == room)
            .and_then(|listed| listed.last_read.clone());
        let before = self.state.aside.replace(Aside {
            room: room.clone(),
            seen,
            ..Default::default()
        });
        if let Some(before) = before {
            self.images_ahead.close(&before.room);
        }
        self.aside_visible.clear();
        self.aside_latest_visible = None;
        vec![Effect::Backend(Command::Room(RoomCommand::Aside(Some(
            room,
        ))))]
    }

    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "only a plugin shows a room beside")
    )]
    fn open_beside(&mut self, room: String) -> Result<Vec<Effect>, String> {
        if self
            .state
            .aside
            .as_ref()
            .is_some_and(|aside| aside.split && aside.room == room)
        {
            return Ok(vec![]);
        }
        // Beside a conversation, a call or the friends list, as the owner's
        // split view is.
        let friends =
            self.state.navigation == Navigation::DirectMessages && self.state.dm_screen.is_some();
        if self.state.selected.is_none() && !friends {
            return Err("nothing is open to show it beside".to_owned());
        }
        if !self.state.can_show_beside(&room) {
            return Err(format!(
                "{room} can't show beside the open room: it's the open one, or not a Discord \
                 channel, thread or DM with messages to show"
            ));
        }
        let mut effects = self.close_aside();
        effects.extend(self.show_aside(room));
        if let Some(aside) = &mut self.state.aside {
            aside.split = true;
        }
        Ok(effects)
    }

    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "only a plugin shows a room beside")
    )]
    fn swap_beside(&mut self) -> Result<Vec<Effect>, String> {
        let (Some(side), Some(main)) = (
            self.state.aside.as_ref().map(|aside| aside.room.clone()),
            self.state.selected.clone(),
        ) else {
            return Err("nothing shows beside the open room".to_owned());
        };
        let can = self.state.rooms.iter().any(|room| {
            room.id == main
                && room.capabilities.contains(Capability::Beside)
                && !room.voice
                && !room.forum
                && !room.locked
                && !room.request
        });
        if !can {
            return Err(format!(
                "{main} can't show beside: it isn't a Discord text room"
            ));
        }
        let mut effects = self.close_aside();
        effects.extend(self.open(side, false));
        effects.extend(self.open_beside(main)?);
        Ok(effects)
    }

    fn close_aside(&mut self) -> Vec<Effect> {
        self.pending_aside = None;
        // A new thread's first message stays in its composer.
        self.first_message = None;
        let Some(aside) = self.state.aside.take() else {
            return vec![];
        };
        self.images_ahead.close(&aside.room);
        self.let_go_unread();
        self.aside_visible.clear();
        self.aside_latest_visible = None;
        vec![Effect::Backend(Command::Room(RoomCommand::Aside(None)))]
    }

    fn expand_aside(&mut self) -> Vec<Effect> {
        let Some(room) = self.state.aside.as_ref().map(|aside| aside.room.clone()) else {
            return vec![];
        };
        let mut effects = self.close_aside();
        effects.extend(self.open(room, false));
        effects
    }

    fn aside_earlier(&mut self) -> Vec<Effect> {
        let Some(aside) = self.state.aside.as_mut() else {
            return vec![];
        };
        if !aside.ready || aside.loading_history || aside.history_start || self.state.busy {
            return vec![];
        }
        aside.loading_history = true;
        aside.history_failed = false;
        vec![Effect::Backend(Command::Room(RoomCommand::Earlier(
            aside.room.clone(),
        )))]
    }

    fn aside_timeline(&mut self, mut messages: Vec<Arc<ChatMessage>>) -> Vec<Effect> {
        if self.state.hide_blocked {
            messages.retain(|message| !message.blocked);
        }
        let Some(aside) = self.state.aside.as_mut() else {
            return vec![];
        };
        if let Some(first) = aside.messages.first()
            && !messages.iter().any(|message| message.item == first.item)
        {
            aside.history_start = false;
        }
        aside.ready = true;
        // A thread is Discord's, ordered by snowflakes, so only one never
        // read needs its newest.
        if aside.seen.is_none() {
            aside.seen = messages.last().map(|newest| newest.item.clone());
        }
        aside.messages = Arc::new(messages);
        let room = aside.room.clone();
        let mut effects = self.mark_aside_read();
        // A thread just started gets the first message its form held.
        if self.first_message.take_if(|first| *first == room).is_some() {
            effects.extend(self.send_in(room));
        }
        effects
    }

    fn aside_history(&mut self, direction: Direction, history: History) {
        let Some(aside) = self.state.aside.as_mut() else {
            return;
        };
        if direction != Direction::Earlier {
            return;
        }
        aside.loading_history = false;
        match history {
            History::Loaded { start, .. } => aside.history_start = start,
            History::Failed => aside.history_failed = true,
        }
    }

    fn mark_aside_read(&self) -> Vec<Effect> {
        let (Some(aside), Some(room), Some(visible)) = (
            self.state.aside.as_ref(),
            self.state.aside_room(),
            self.aside_latest_visible.as_deref(),
        ) else {
            return vec![];
        };
        if !aside.ready
            || !self.feed_asks.focused
            || self.state.search_shown().is_some()
            || (room.unread == 0 && room.mentions == 0)
            || self.held_unread.as_ref() == Some(&room.id)
            || !aside
                .messages
                .last()
                .is_some_and(|message| message.item == visible)
        {
            return vec![];
        }
        vec![Effect::Backend(Command::Room(RoomCommand::MarkRead {
            room: room.id.clone(),
            sync: self.state.sync_discord_reads,
        }))]
    }

    fn send_aside(&mut self) -> Vec<Effect> {
        match self.state.aside.as_ref().map(|aside| aside.room.clone()) {
            Some(room) => self.send_in(room),
            None => vec![],
        }
    }
}
