//! Showing a conversation only once its messages are here: what was on
//! screen stays until then (docs/client/navigation.md).

use super::*;
use crate::pictures::tag_badge;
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
    /// Has the messages a click on `place` opens on loaded ahead of it.
    fn prefetch(&self, place: &Ahead, sure: bool) -> Vec<Effect>;
    /// Keeps an event about the conversation on its way until it shows.
    fn hold_for_opening(&mut self, event: Event) -> Option<Event>;
    /// Shows the conversation on its way once it's ready, or once Discord
    /// went and it can't be; one that's no longer listed is forgotten.
    fn settle_opening(&mut self) -> Vec<Effect>;
}

trait RoomsOpeningHelpers {
    /// Asks for the pictures on screen as the conversation on its way shows,
    /// and says whether any, or the Activity panel, is still to come.
    fn awaits_pictures(&mut self) -> (bool, Vec<Effect>);
}

/// The avatars, emoji and icons `message`'s row draws. Someone blocked or
/// ignored shows collapsed.
fn row_pictures(message: &ChatMessage, cosmetics: Cosmetics) -> impl Iterator<Item = &str> {
    let reply = message.reply.as_ref();
    message
        .avatar
        .as_deref()
        .into_iter()
        .chain(tag_badge(cosmetics, &message.tag))
        .chain(reply.and_then(|reply| reply.avatar.as_deref()))
        .chain(reply.and_then(|reply| tag_badge(cosmetics, &reply.tag)))
        .chain(message.all_emoji().map(|emoji| emoji.picture.as_str()))
        .filter(|url| !url.is_empty() && !message.blocked && !message.ignored)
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
        self.images_ahead.clear();
        self.state.forwarding = None;
        self.state.opening = Some(opening);
        effects.extend(self.ask_activity());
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
        tracing::debug!(
            waited_ms = opening.chosen_at.elapsed().as_secs_f32() * 1000.0,
            "a conversation shows"
        );
        // The visit was noted as it was chosen, and an onboarding form that
        // opened since is over the conversation.
        let walking = std::mem::replace(&mut self.state.nav_walking, true);
        let onboarding = self.state.onboarding.take();
        let ahead = self.feed_asks.ahead.take();
        if let Some(people) = ahead.filter(|(room, _)| *room == opening.room) {
            self.state.activity_people = Some(people);
        }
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

    fn prefetch(&self, place: &Ahead, sure: bool) -> Vec<Effect> {
        let state = &self.state;
        let opens_on = match place {
            Ahead::Image { .. } => None,
            Ahead::Room(room) => Some(room.as_str()),
            Ahead::Place(place) if *place == state.navigation => None,
            // Without a DM open there, they open on the friends list.
            Ahead::Place(place) => self.opens_on(place).filter(|room| {
                *place != Navigation::DirectMessages
                    || self
                        .last_selected
                        .get(place)
                        .is_some_and(|last| last == room)
            }),
        };
        let Some(room) = opens_on else {
            return vec![];
        };
        let wanted = !state.preview && state.discord().online && state.chosen() != Some(room);
        let listed = state.rooms.iter().find(|listed| {
            listed.id == room
                && listed.network == Network::Discord
                && !(listed.voice || listed.forum || listed.locked)
        });
        let Some(listed) = listed.filter(|_| wanted) else {
            return vec![];
        };
        vec![Effect::Backend(Command::Room(RoomCommand::Prefetch {
            room: room.to_owned(),
            read: self.marker_of(listed),
            sure,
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
        if opening.failed() || !state.discord().online {
            return self.show_opening();
        }
        if !opening.ready() {
            return vec![];
        }
        let (waits, mut effects) = self.awaits_pictures();
        if !waits {
            effects.extend(self.show_opening());
        }
        effects
    }
}

impl RoomsOpeningHelpers for Application {
    fn awaits_pictures(&mut self) -> (bool, Vec<Effect>) {
        let activity = self.awaits_activity();
        let beside = self
            .draws_beside
            .map_or_else(Vec::new, |beside| beside(self));
        let state = &mut self.state;
        let Some(opening) = &mut state.opening else {
            return (false, vec![]);
        };
        let view = opening.in_view(self.view_height);
        let rows = &opening.messages()[view.clone()];
        let items = rows.iter().map(|message| message.item.clone()).collect();
        let invites: Vec<String> = self
            .finds_invites
            .into_iter()
            .flat_map(|find| rows.iter().flat_map(move |message| find(&message.body)))
            .collect();
        let icons = invites
            .iter()
            .filter_map(|code| match state.inline_invites.get(code) {
                Some(InlineInvite::Valid(preview)) => preview.icon.as_deref(),
                _ => None,
            });
        let mut seen = HashSet::new();
        let pictures: Vec<String> = rows
            .iter()
            .flat_map(|message| row_pictures(message, state.cosmetics))
            .chain(icons)
            .chain(beside.iter().map(String::as_str))
            .filter(|url| seen.insert(*url))
            .map(str::to_owned)
            .collect();
        let mut effects = Vec::new();
        if opening.view(items, pictures, invites) {
            effects.push(Effect::Backend(Command::Room(
                RoomCommand::VisibleMessages {
                    room: opening.room.clone(),
                    items: opening.items().to_vec(),
                    at_end: false,
                },
            )));
        }
        let previews = opening.awaits_previews(view);
        let invites = opening.invites().iter().any(|code| {
            matches!(
                state.inline_invites.get(code),
                None | Some(InlineInvite::Loading)
            )
        });
        let mut missing = 0_usize;
        let mut wanted = Vec::new();
        for url in opening.pictures() {
            if state.pictures.contains_key(url) || self.absent_pictures.contains(url) {
                continue;
            }
            missing += 1;
            if self.requested_pictures.insert(url.clone()) {
                wanted.push(url.clone());
            }
        }
        if !wanted.is_empty() {
            effects.push(Effect::Backend(Command::Media(MediaCommand::Pictures(
                wanted,
            ))));
        }
        let awaited = activity || previews || invites || missing > 0;
        let patient = opening.patience().is_none_or(|left| !left.is_zero());
        if awaited && !patient {
            tracing::debug!(
                activity,
                previews,
                invites,
                pictures = missing,
                "a conversation shows without all it waited for"
            );
        }
        (awaited && patient, effects)
    }
}
