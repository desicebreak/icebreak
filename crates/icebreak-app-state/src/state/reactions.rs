//! Who reacted to a message, as Discord's client shows them
//! (the behaviour is in the expressions area; this file holds the types)

use super::*;
use icebreak_model::chat::{PollAnswer, Reactor};

/// How many people the Reactions window loads at a time.
pub const REACTOR_PAGE: u32 = 100;

/// A message's Reactions window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReactionsWindow {
    pub room: String,
    pub item: String,
    /// It lists who voted in the message's poll rather than who reacted.
    pub poll: bool,
    /// The reaction whose people show, or the poll answer's id.
    pub key: String,
    pub people: Vec<Reactor>,
    pub loading: bool,
    /// A page came short: there's no one after it, whatever the count says.
    pub ended: bool,
    pub error: Option<String>,
    /// This account may remove others' reactions here: a Discord
    /// moderator's.
    pub can_remove: bool,
}

impl ReactionsWindow {
    /// Asks for the page of the window's people after the person `after`.
    pub fn page(&self, after: Option<String>) -> Command {
        let (room, item) = (self.room.clone(), self.item.clone());
        match self.key.parse() {
            Ok(answer) if self.poll => Command::Room(RoomCommand::Voters {
                room,
                item,
                answer,
                after,
                limit: REACTOR_PAGE,
            }),
            _ => Command::Room(RoomCommand::Reactors {
                room,
                item,
                key: self.key.clone(),
                after,
                limit: REACTOR_PAGE,
            }),
        }
    }
}

impl AppState {
    /// The Reactions window's message's reactions, as its column lists
    /// them: the most first, ties as the message has them.
    pub fn window_reactions(&self) -> Vec<&Reaction> {
        let Some(window) = &self.reactions else {
            return vec![];
        };
        let mut reactions: Vec<&Reaction> = self
            .message(&window.item)
            .map(|message| message.reactions.iter().collect())
            .unwrap_or_default();
        reactions.sort_by_key(|reaction| std::cmp::Reverse(reaction.count));
        reactions
    }

    /// The answers of the poll whose voters the window lists, in its order.
    pub fn window_answers(&self) -> &[PollAnswer] {
        self.reactions
            .as_ref()
            .filter(|window| window.poll)
            .and_then(|window| self.message(&window.item)?.poll.as_ref())
            .map_or(&[], |poll| &poll.answers)
    }

    /// Discord has more of the window's people than it loaded.
    pub fn more_reactors(&self) -> bool {
        self.reactions.as_ref().is_some_and(|window| {
            let count = if window.poll {
                self.window_answers()
                    .iter()
                    .find(|answer| answer.id.to_string() == window.key)
                    .map(|answer| answer.votes)
            } else {
                self.reaction(&window.item, &window.key)
                    .map(|reaction| reaction.count)
            };
            !window.ended && count.is_some_and(|count| count > window.people.len())
        })
    }

    pub fn reaction(&self, item: &str, key: &str) -> Option<&Reaction> {
        self.message(item)?
            .reactions
            .iter()
            .find(|reaction| reaction.key == key)
    }
}
