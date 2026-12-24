//! Jumping around a conversation and loading its history.

use super::*;
use icebreak_protocol::chat::{Direction, History};

#[doc(hidden)]
pub trait MessagesHistoryActions {
    /// Brings a message of the selected room into view: at once when the
    /// timeline has it, else once the messages around it, which the backend
    /// loads in place of the timeline, come.
    fn jump(&mut self, item: String, unread: bool) -> Vec<Effect>;
    /// Opens a room, unless it's open, and brings its message into view.
    fn jump_in_room(&mut self, room: String, item: String) -> Vec<Effect>;
    /// Asks for the messages around an item of the selected room, which show
    /// in place of its timeline. Pages on their way are for what shows now,
    /// which the backend drops.
    fn focus(&mut self, item: String) -> Vec<Effect>;
    /// Loads the page after a window's newest message, as the timeline does
    /// when scrolled near its end.
    fn later(&mut self) -> Vec<Effect>;
    /// Shows the newest messages again in place of a window of older ones,
    /// or of the one on its way.
    fn jump_to_present(&mut self) -> Vec<Effect>;
    /// Jumps to the present of `room` for a message sent there, if it's open.
    fn show_present_of(&mut self, room: &str) -> Vec<Effect>;
    /// Takes in how loading history for the selected room ended.
    fn history_loaded(&mut self, direction: Direction, history: History) -> Vec<Effect>;
    /// Brings the message being sought into view once the timeline has it.
    /// One that isn't there once the messages around it came, as when it
    /// was deleted, is noted.
    fn seek(&mut self) -> Vec<Effect>;
    /// The newest message came into view or left it. Once it's read past
    /// the "New" divider, the bar back to the divider goes, and an unread
    /// Discord channel is read.
    fn read_latest(&mut self) -> Vec<Effect>;
    /// Puts the "New" divider above the first message after the one last
    /// read when the room was opened, once the timeline has it. Discord's
    /// messages are ordered by their snowflakes, so the divider goes in even
    /// when the last read message is gone; when the timeline has no message
    /// that old, the messages around the last read one load in its place,
    /// as a window, unless they did already. A Matrix room's divider waits
    /// for the message its read receipt is on. The timeline then shows the
    /// divider at its top, once.
    fn place_unread(&mut self) -> Vec<Effect>;
}
impl MessagesHistoryActions for Application {
    fn jump(&mut self, item: String, unread: bool) -> Vec<Effect> {
        self.seeking = Some(Seeking {
            item: item.clone(),
            unread,
        });
        if self.state.preview
            || self
                .state
                .messages
                .iter()
                .any(|message| message.item == item)
        {
            return self.seek();
        }
        self.focus(item)
    }

    fn jump_in_room(&mut self, room: String, item: String) -> Vec<Effect> {
        let mut effects = vec![];
        // A voice channel's message shows in its chat.
        if self.state.selected.as_ref() != Some(&room) || !self.state.shows_text() {
            effects = self.open(room.clone(), true);
        }
        if let Some(around) = self.jump_when_opened(&room, &item) {
            self.pending_jump = None;
            effects.extend(around);
            return effects;
        }
        // One it can't wait for shows at once.
        if self
            .state
            .opening
            .as_ref()
            .is_some_and(|opening| opening.room == room)
        {
            effects.extend(self.show_opening());
        }
        if self.state.selected.as_ref() == Some(&room) {
            self.pending_jump = None;
            effects.extend(self.jump(item, false));
        } else {
            // A room that isn't listed opens once it is.
            self.pending_jump =
                (self.pending_open.as_deref() == Some(room.as_str())).then_some((room, item));
        }
        effects
    }

    fn focus(&mut self, item: String) -> Vec<Effect> {
        let Some(room) = self
            .state
            .selected_room()
            .filter(|room| self.state.shows_text() && !room.locked)
            .map(|room| room.id.clone())
        else {
            self.seeking = None;
            return vec![];
        };
        self.focusing = true;
        self.state.loading_history = false;
        self.state.history_failed = false;
        self.state.loading_later = false;
        self.state.later_failed = false;
        vec![Effect::Backend(Command::Room(RoomCommand::Around {
            room,
            item,
        }))]
    }

    fn later(&mut self) -> Vec<Effect> {
        if self.state.preview
            || self.state.busy
            || !self.state.room_ready
            || !self.state.detached
            || self.state.loading_later
            || self.focusing
        {
            return vec![];
        }
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        self.state.loading_later = true;
        self.state.later_failed = false;
        vec![Effect::Backend(Command::Room(RoomCommand::Later(room)))]
    }

    fn jump_to_present(&mut self) -> Vec<Effect> {
        self.state.present_jump += 1;
        if !self.state.detached && !self.focusing {
            return vec![];
        }
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        self.state.detached = false;
        self.focusing = false;
        self.seeking = None;
        self.state.loading_later = false;
        self.state.later_failed = false;
        self.state.loading_history = false;
        self.state.history_failed = false;
        // Where the newest messages start is known once they show: until
        // then the window does, and its start isn't theirs to load before.
        vec![Effect::Backend(Command::Room(RoomCommand::Present(room)))]
    }

    fn show_present_of(&mut self, room: &str) -> Vec<Effect> {
        if self.state.selected.as_deref() == Some(room) {
            self.jump_to_present()
        } else {
            vec![]
        }
    }

    fn history_loaded(&mut self, direction: Direction, history: History) -> Vec<Effect> {
        match direction {
            Direction::Latest => return self.latest_loaded(history),
            Direction::Earlier => self.state.loading_history = false,
            Direction::Later => self.state.loading_later = false,
            // The window comes next, as a timeline.
            Direction::Around if !self.focusing => return vec![],
            Direction::Around => {
                self.focusing = false;
                self.divider_waits = false;
            }
            Direction::Kept => {
                self.focusing = false;
                self.divider_waits = true;
                // Should the newest page not reach the last read message, the
                // messages around it are still to be asked for.
                if let Some((_, asked)) = &mut self.read_marker {
                    *asked = false;
                }
            }
        }
        match history {
            History::Loaded { start, present } => {
                self.state.history_start = start;
                self.state.detached = !present;
            }
            History::Failed => match direction {
                Direction::Earlier => self.state.history_failed = true,
                Direction::Later => self.state.later_failed = true,
                Direction::Around => self.seeking = None,
                Direction::Kept | Direction::Latest => {}
            },
        }
        // What the window shows is said when it comes.
        if matches!(direction, Direction::Around | Direction::Kept) {
            return vec![];
        }
        let mut effects = self.place_unread();
        effects.extend(self.seek());
        effects
    }

    fn seek(&mut self) -> Vec<Effect> {
        if self.focusing {
            return vec![];
        }
        let Some(seeking) = self.seeking.take() else {
            return vec![];
        };
        if self
            .state
            .messages
            .iter()
            .any(|message| message.item == seeking.item)
        {
            if seeking.unread {
                self.state.unread_jump += 1;
            } else {
                let count = self.state.jump.as_ref().map_or(0, |(_, count)| count + 1);
                self.state.jump = Some((seeking.item, count));
            }
        } else if !seeking.unread {
            self.state.notice =
                Some("Icebreak couldn't find that message. It may have been deleted.".into());
        }
        vec![]
    }

    fn read_latest(&mut self) -> Vec<Effect> {
        if self.state.reading
            && self.state.room_ready
            && !self.state.detached
            && self.read_marker.is_none()
        {
            self.state.caught_up = true;
        }
        self.mark_discord_read()
    }

    fn place_unread(&mut self) -> Vec<Effect> {
        self.place_seen();
        let Some((marker, asked)) = self.read_marker.take() else {
            return vec![];
        };
        let messages = Arc::clone(&self.state.messages);
        if !self.state.room_ready || messages.is_empty() || self.focusing {
            self.read_marker = Some((marker, asked));
            return vec![];
        }
        let unread = |message: &Arc<ChatMessage>| !message.own;
        // A message asked for since the room opened, as a search result in
        // another channel, keeps the view and the window around it.
        let jumping = self.state.jump.is_some()
            || self.seeking.as_ref().is_some_and(|seeking| !seeking.unread);
        let first = match ids::item_order(&marker) {
            Some(read) => {
                let after = |message: &Arc<ChatMessage>| {
                    ids::item_order(&message.item).is_some_and(|order| order > read)
                };
                let reached = messages.iter().any(|message| {
                    ids::item_order(&message.item).is_some_and(|order| order <= read)
                });
                if !reached && !self.state.history_start && !asked && !jumping {
                    self.read_marker = Some((marker.clone(), true));
                    return self.focus(marker);
                }
                // Past that, the divider goes above the oldest message loaded.
                messages
                    .iter()
                    .position(|message| after(message) && unread(message))
            }
            None => messages
                .iter()
                .position(|message| message.item == marker)
                .and_then(|at| {
                    let next = messages[at + 1..].iter().position(unread)?;
                    Some(at + 1 + next)
                }),
        };
        match first {
            // Messages newer than those kept may be missing. A divider placed
            // now would end what shows, and the view would follow past them.
            Some(_) if self.divider_waits => self.read_marker = Some((marker, asked)),
            Some(first) => {
                self.state.first_unread = Some(messages[first].item.clone());
                if !jumping {
                    self.state.unread_jump += 1;
                }
                // The view leaves the newest message for the divider, or a
                // message asked for; it says so once it's back.
                self.state.reading = false;
            }
            // Not loaded yet, or nothing is unread after all; newer messages
            // may still come with the rest of the timeline.
            None => self.read_marker = Some((marker, asked)),
        }
        vec![]
    }
}
