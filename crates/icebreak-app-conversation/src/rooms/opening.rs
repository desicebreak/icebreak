//! Showing a conversation only once its messages are here: what was on
//! screen stays until then (docs/client/navigation.md).

use super::*;
use icebreak_app_state::state::opening::Opening;

#[doc(hidden)]
pub trait RoomsOpeningActions {
    /// Asks for the conversation and leaves what's on screen until its
    /// messages came; `None` when it shows at once instead, as there's
    /// nothing to wait for or nothing on screen to keep.
    fn begin_opening(&mut self, id: &str, chat: bool) -> Option<Vec<Effect>>;
    /// Has the conversation on its way show `item` when it does. `None` when
    /// it isn't on its way, or the messages around `item` can't be asked for.
    fn jump_when_opened(&mut self, room: &str, item: &str) -> Option<Vec<Effect>>;
    /// Stays on `screen`, chosen again while a conversation was on its way.
    fn leave_opening(&mut self, screen: HistoryPlace) -> Vec<Effect>;
    /// Shows the conversation on its way with what came of it so far, as
    /// typing does: the text goes to the conversation chosen.
    fn show_opening(&mut self) -> Vec<Effect>;
    /// Has the messages of a room in the lists loaded ahead of a click.
    fn prefetch(&self, room: &str) -> Vec<Effect>;
    /// Keeps an event about the conversation on its way until it shows.
    fn hold_for_opening(&mut self, event: Event) -> Option<Event>;
    /// Shows the conversation on its way once it's ready, or once Discord
    /// went and it can't be; one that's no longer listed is forgotten.
    fn settle_opening(&mut self) -> Vec<Effect>;
}

impl RoomsOpeningActions for Application {
    fn begin_opening(&mut self, id: &str, chat: bool) -> Option<Vec<Effect>> {
        let state = &self.state;
        let on_screen =
            state.selected.is_some() || state.dm_screen.is_some() || state.browse.is_some();
        if !self.waits_to_show || state.preview || !on_screen || !state.discord().online {
            return None;
        }
        let room = state
            .rooms
            .iter()
            .find(|room| room.id == id && state.in_scope(room))?;
        let chat = chat && room.voice_chat();
        let messages = (!room.voice || chat) && !room.forum && !room.locked;
        // The thread beside has its events to itself.
        let beside = state.aside.as_ref().is_some_and(|aside| aside.room == id);
        if room.network != Network::Discord || !messages || beside {
            return None;
        }
        if state
            .opening
            .as_ref()
            .is_some_and(|opening| opening.room == id && opening.chat == chat)
        {
            return Some(vec![]);
        }
        let marker = self
            .marker_of(room)
            .map(|marker| (ids::item_order(&marker).is_some(), marker))
            .map(|(asked, marker)| (marker, asked));
        let mut opening = Opening::new(id.to_owned(), chat, marker);
        opening.seen.clone_from(&room.last_read);
        let mut effects = vec![Effect::Backend(Command::Room(RoomCommand::Open(
            id.to_owned(),
        )))];
        if let Some((marker, true)) = &opening.marker {
            effects.push(Effect::Backend(Command::Room(RoomCommand::Around {
                room: id.to_owned(),
                item: marker.clone(),
            })));
        }
        if !self.state.nav_walking {
            let previous = self.state.place();
            self.state
                .record_visit(previous, &HistoryPlace::Room(id.to_owned()));
        }
        self.last_selected
            .insert(self.state.navigation.clone(), id.to_owned());
        // What it was chosen from goes at once.
        self.state.profile = None;
        self.state.viewer = None;
        self.state.forwarding = None;
        self.state.opening = Some(opening);
        Some(effects)
    }

    fn jump_when_opened(&mut self, room: &str, item: &str) -> Option<Vec<Effect>> {
        let opening = self.state.opening.as_mut()?;
        if opening.room != room || ids::item_order(item).is_none() {
            return None;
        }
        opening.jump = Some(item.to_owned());
        opening.focusing = true;
        Some(vec![Effect::Backend(Command::Room(RoomCommand::Around {
            room: room.to_owned(),
            item: item.to_owned(),
        }))])
    }

    fn leave_opening(&mut self, screen: HistoryPlace) -> Vec<Effect> {
        if !self.state.nav_walking {
            let previous = self.state.place();
            self.state.record_visit(previous, &screen);
        }
        self.last_selected.remove(&self.state.navigation);
        self.state.opening = None;
        vec![Effect::Backend(Command::Room(RoomCommand::CloseRoom))]
    }

    fn show_opening(&mut self) -> Vec<Effect> {
        let Some(opening) = self.state.opening.take() else {
            return vec![];
        };
        // The visit was noted as it was chosen, and an onboarding form that
        // opened since is over the conversation.
        let walking = std::mem::replace(&mut self.state.nav_walking, true);
        let onboarding = self.state.onboarding.take();
        let mut effects = self.show_now(opening.room.clone(), opening.chat);
        self.state.nav_walking = walking;
        self.state.onboarding = onboarding;
        // They were asked for as it was chosen.
        effects.retain(|effect| {
            !matches!(
                effect,
                Effect::Backend(Command::Room(
                    RoomCommand::Open(room) | RoomCommand::Around { room, .. }
                )) if *room == opening.room
            )
        });
        // Whether its window came is for the events held to say.
        self.focusing =
            opening.jump.is_some() || opening.marker.as_ref().is_some_and(|(_, asked)| *asked);
        self.read_marker.clone_from(&opening.marker);
        self.state.seen.clone_from(&opening.seen);
        self.seeking = opening.jump.clone().map(|item| Seeking {
            item,
            unread: false,
        });
        self.opened.extend(opening.into_held());
        effects
    }

    fn prefetch(&self, room: &str) -> Vec<Effect> {
        let state = &self.state;
        let wanted = !state.preview
            && state.discord().online
            && state.chosen() != Some(room)
            && state.rooms.iter().any(|listed| {
                listed.id == room
                    && listed.network == Network::Discord
                    && !(listed.voice || listed.forum || listed.locked)
            });
        if !wanted {
            return vec![];
        }
        vec![Effect::Backend(Command::Room(RoomCommand::Prefetch {
            room: room.to_owned(),
        }))]
    }

    fn hold_for_opening(&mut self, event: Event) -> Option<Event> {
        match &mut self.state.opening {
            Some(opening) => opening.hold(event),
            None => Some(event),
        }
    }

    fn settle_opening(&mut self) -> Vec<Effect> {
        let Some(opening) = &self.state.opening else {
            return vec![];
        };
        let state = &self.state;
        let listed = state
            .rooms
            .iter()
            .any(|room| room.id == opening.room && state.in_scope(room));
        if !listed {
            self.state.opening = None;
            // The backend left the conversation on screen for it.
            return match self.state.selected.clone() {
                Some(id)
                    if self
                        .state
                        .selected_room()
                        .is_some_and(|room| self.state.in_scope(room)) =>
                {
                    self.select(id)
                }
                _ => self.restore_selection(),
            };
        }
        if opening.ready() || !state.discord().online {
            self.show_opening()
        } else {
            vec![]
        }
    }
}
