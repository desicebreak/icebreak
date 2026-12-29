//! Who reacted to a message, as Discord's client shows them: a message's
//! "View Reactions" opens a window listing everyone, one reaction at a time, a
//! page at a time. The window keeps no one once it closes. The same window
//! lists who voted in a Discord poll, one answer at a time.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::reactions::*;
use icebreak_model::chat::{Permission, Reactor};

#[doc(hidden)]
pub trait ReactionsActions {
    /// Open a message's Reactions window, by item, on `key`, or on the
    /// reaction most reacted with.
    fn show_reactions(&mut self, item: String, key: Option<String>) -> Vec<Effect>;
    /// Open the window on who voted in a message's poll, by item: for
    /// `answer`, or the first.
    fn show_voters(&mut self, item: String, answer: Option<u64>) -> Vec<Effect>;
    fn close_reactions(&mut self) -> Vec<Effect>;
    /// Show who reacted with another of the window's reactions.
    fn show_reactors(&mut self, key: String) -> Vec<Effect>;
    /// Load the window's next page of people.
    fn more_reactors(&mut self) -> Vec<Effect>;
    /// Remove someone's reaction from the window: this account's, or as a
    /// moderator anyone's.
    fn remove_reactor(&mut self, user: String) -> Vec<Effect>;
    /// A page of people came, for the window, or didn't.
    fn reactors_came(
        &mut self,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
        result: Result<Vec<Reactor>, String>,
    );
}

impl ReactionsActions for Application {
    fn show_reactions(&mut self, item: String, key: Option<String>) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        self.state.reactions = Some(ReactionsWindow {
            can_remove: Network::of(&room)
                .info()
                .rooms
                .contains(Capability::RemoveReactions)
                && self.may(&room, Permission::ManageMessages),
            room,
            item,
            ..Default::default()
        });
        let key = key.or_else(|| {
            self.state
                .window_reactions()
                .first()
                .map(|reaction| reaction.key.clone())
        });
        match key {
            Some(key) => self.show_reactors(key),
            None => {
                self.state.reactions = None;
                vec![]
            }
        }
    }

    fn show_voters(&mut self, item: String, answer: Option<u64>) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        let Some(first) = self
            .state
            .message(&item)
            .and_then(|message| message.poll.as_ref()?.answers.first())
            .map(|answer| answer.id)
        else {
            return vec![];
        };
        self.state.reactions = Some(ReactionsWindow {
            room,
            item,
            poll: true,
            ..Default::default()
        });
        self.show_reactors(answer.unwrap_or(first).to_string())
    }

    fn close_reactions(&mut self) -> Vec<Effect> {
        self.state.reactions = None;
        vec![]
    }

    fn show_reactors(&mut self, key: String) -> Vec<Effect> {
        let preview = self.state.preview;
        let Some(window) = &mut self.state.reactions else {
            return vec![];
        };
        window.key = key;
        window.people.clear();
        window.ended = false;
        window.error = None;
        window.loading = !preview;
        if preview {
            return vec![];
        }
        vec![Effect::Backend(window.page(None))]
    }

    fn more_reactors(&mut self) -> Vec<Effect> {
        let more = self.state.more_reactors();
        let Some(window) = &mut self.state.reactions else {
            return vec![];
        };
        if window.loading || window.error.is_some() || !more {
            return vec![];
        }
        window.loading = true;
        let after = window.people.last().map(|person| person.id.clone());
        vec![Effect::Backend(window.page(after))]
    }

    fn remove_reactor(&mut self, user: String) -> Vec<Effect> {
        let Some(window) = &mut self.state.reactions else {
            return vec![];
        };
        let Some(at) = window.people.iter().position(|person| person.id == user) else {
            return vec![];
        };
        let mine = window.people[at].me;
        // A vote is taken back from its poll, not here.
        if window.poll || (!mine && !window.can_remove) {
            return vec![];
        }
        window.people.remove(at);
        let (room, item, key) = (window.room.clone(), window.item.clone(), window.key.clone());
        if mine {
            return self.react(item, key);
        }
        vec![Effect::Backend(Command::Room(RoomCommand::RemoveReactor {
            room,
            item,
            key,
            user,
        }))]
    }

    fn reactors_came(
        &mut self,
        item: String,
        key: String,
        after: Option<String>,
        limit: u32,
        result: Result<Vec<Reactor>, String>,
    ) {
        if limit == REACTOR_PAGE
            && let Some(window) = &mut self.state.reactions
            && window.item == item
            && window.key == key
            && window.loading
            && window.people.last().map(|person| &person.id) == after.as_ref()
        {
            window.loading = false;
            match &result {
                Ok(people) => {
                    for person in people {
                        if !window.people.iter().any(|known| known.id == person.id) {
                            window.people.push(person.clone());
                        }
                    }
                }
                Err(error) => window.error = Some(error.clone()),
            }
            window.ended = result
                .as_ref()
                .is_ok_and(|people| people.len() < REACTOR_PAGE as usize);
        }
    }
}
