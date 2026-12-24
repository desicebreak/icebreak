//! The conversation chosen last, while what was on screen before it stays.

use super::first_look::{OpensAt, awaits_picture, in_view};
use super::*;
use icebreak_model::chat::first_new;
use icebreak_protocol::chat::{Direction, History};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

/// How long its messages wait for their pictures: a slow download keeps
/// nobody from reading, and its place is held.
const PATIENCE: Duration = Duration::from_millis(1500);

/// What will be on screen as the conversation shows.
#[derive(Default)]
struct View {
    /// The messages, by item.
    items: Vec<String>,
    /// The avatars, emoji and icons they draw, by address.
    pictures: Vec<String>,
    /// The invites they link, whose cards show what they're to.
    invites: Vec<String>,
    /// When its pictures were first asked for.
    since: Option<Instant>,
}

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
    /// When it was chosen, for the log.
    pub chosen_at: Instant,
    /// Its timeline came.
    timeline: bool,
    /// A page of its history came.
    page: bool,
    /// It can't be had, which it shows to say why.
    failed: bool,
    /// What the backend said of it, in order, for when it shows.
    held: Vec<Event>,
    view: View,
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
            chosen_at: Instant::now(),
            timeline: false,
            page: false,
            failed: false,
            held: vec![],
            view: View::default(),
        }
    }

    /// Whether its messages are here, or won't come.
    pub fn ready(&self) -> bool {
        self.failed || (self.timeline && self.page)
    }

    /// Whether it can't be had.
    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Its messages as they came last.
    pub fn messages(&self) -> &[Arc<ChatMessage>] {
        self.held
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::Room(RoomEvent::Timeline { messages, .. }) => Some(messages.as_slice()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// Who its member list shows, as it came last, and where they fall in it.
    pub fn members(&self) -> (&[ChatMember], Option<&MemberRows>) {
        self.held
            .iter()
            .rev()
            .find_map(|event| match event {
                Event::People(PeopleEvent::Members {
                    members: Ok(members),
                    ..
                }) => Some((members.as_slice(), None)),
                Event::People(PeopleEvent::MemberRows { members, rows, .. }) => {
                    Some((members.as_slice(), Some(rows)))
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    /// The messages on screen as it shows in a window `height` high.
    pub fn in_view(&self, height: f32) -> Range<usize> {
        let messages = self.messages();
        let jump = self
            .jump
            .as_ref()
            .and_then(|item| messages.iter().position(|message| message.item == *item));
        let unread = || {
            let (marker, _) = self.marker.as_ref()?;
            let first = first_new(messages, Some(marker));
            let after = messages
                .get(first..)?
                .iter()
                .position(|message| !message.own)?;
            Some(first + after)
        };
        let at = match jump {
            Some(at) => OpensAt::Middle(at),
            None => unread().map_or(OpensAt::End, OpensAt::Top),
        };
        in_view(messages, at, height)
    }

    /// Notes what will be on screen; true when the messages are others than
    /// before, so the backend is told of them.
    pub fn view(
        &mut self,
        items: Vec<String>,
        pictures: Vec<String>,
        invites: Vec<String>,
    ) -> bool {
        self.view.pictures = pictures;
        self.view.invites = invites;
        self.view.since.get_or_insert_with(Instant::now);
        let moved = self.view.items != items;
        self.view.items = items;
        moved
    }

    /// The messages on screen as it shows, by item.
    pub fn items(&self) -> &[String] {
        &self.view.items
    }

    /// The avatars, emoji and icons on screen as it shows.
    pub fn pictures(&self) -> &[String] {
        &self.view.pictures
    }

    /// The invites linked on screen as it shows.
    pub fn invites(&self) -> &[String] {
        &self.view.invites
    }

    /// Whether a photo or video on screen as it shows is still to come.
    pub fn awaits_previews(&self, view: Range<usize>) -> bool {
        self.messages()[view]
            .iter()
            .filter(|message| !message.blocked && !message.ignored)
            .flat_map(|message| &message.attachments)
            .any(awaits_picture)
    }

    /// How much longer it waits for its pictures; none while it waits for
    /// its messages.
    pub fn patience(&self) -> Option<Duration> {
        Some(PATIENCE.saturating_sub(self.view.since?.elapsed()))
    }

    /// Has it show without what hasn't come, for the tests.
    pub fn give_up(&mut self) {
        self.view.since = Instant::now().checked_sub(PATIENCE);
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
        // The newest timeline says it all; one right after another replaces it.
        if let (
            Event::Room(RoomEvent::Timeline { .. }),
            Some(last @ Event::Room(RoomEvent::Timeline { .. })),
        ) = (&event, self.held.last_mut())
        {
            *last = event;
        } else {
            self.held.push(event);
        }
        None
    }

    /// What was held, to apply now that it shows.
    pub fn into_held(self) -> Vec<Event> {
        self.held
    }
}
