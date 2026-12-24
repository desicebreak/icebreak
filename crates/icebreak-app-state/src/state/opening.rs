//! The conversation chosen last, while what was on screen before it stays.

use super::*;
use icebreak_protocol::chat::{Direction, History};

/// A conversation on its way: it was chosen and asked for, and shows once its
/// messages came. What was on screen stays until then, so nobody sees an
/// empty conversation fill in.
pub struct Opening {
    pub room: String,
    /// A voice channel's chat rather than its call.
    pub chat: bool,
    /// Where the "New" divider goes, and whether the messages around it were
    /// asked for: [`Application::read_marker`] once it shows.
    pub marker: Option<(String, bool)>,
    /// The last message read as it was chosen.
    pub seen: Option<String>,
    /// The message to bring into view once it shows.
    pub jump: Option<String>,
    /// The messages around one were asked for and aren't here, so a timeline
    /// that comes isn't theirs.
    pub focusing: bool,
    /// Its timeline came.
    timeline: bool,
    /// A page of its history came.
    page: bool,
    /// It can't be had, which it shows to say why.
    failed: bool,
    /// What the backend said of it, in order, for when it shows.
    held: Vec<Event>,
}

impl Opening {
    pub fn new(room: String, chat: bool, marker: Option<(String, bool)>) -> Self {
        Self {
            room,
            chat,
            focusing: marker.as_ref().is_some_and(|(_, asked)| *asked),
            marker,
            seen: None,
            jump: None,
            timeline: false,
            page: false,
            failed: false,
            held: vec![],
        }
    }

    /// Whether its messages are here, or won't come.
    pub fn ready(&self) -> bool {
        self.failed || (self.timeline && self.page)
    }

    /// Keeps `event` until the conversation shows, when it's about it; gives
    /// back any other.
    pub fn hold(&mut self, event: Event) -> Option<Event> {
        let room = match &event {
            Event::Room(
                RoomEvent::Timeline { room, .. }
                | RoomEvent::HistoryLoaded { room, .. }
                | RoomEvent::RoomError { room, .. }
                | RoomEvent::MentionGroups { room, .. }
                | RoomEvent::Topic { room, .. }
                | RoomEvent::Typing { room, .. },
            )
            | Event::People(
                PeopleEvent::Members { room, .. } | PeopleEvent::MemberRows { room, .. },
            ) => room,
            _ => return Some(event),
        };
        if *room != self.room {
            return Some(event);
        }
        match &event {
            Event::Room(RoomEvent::Timeline { .. }) => self.timeline |= !self.focusing,
            Event::Room(RoomEvent::RoomError { .. }) => self.failed = true,
            Event::Room(RoomEvent::HistoryLoaded {
                direction, history, ..
            }) => {
                self.failed |= *history == History::Failed;
                // The window comes next, as a timeline.
                if matches!(direction, Direction::Around | Direction::Kept) {
                    self.focusing = false;
                }
                self.page |= !self.focusing;
            }
            _ => {}
        }
        self.held.push(event);
        None
    }

    /// What was held, to apply now that it shows.
    pub fn into_held(self) -> Vec<Event> {
        self.held
    }
}
