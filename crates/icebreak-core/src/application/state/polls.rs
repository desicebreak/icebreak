//! Discord polls: making one, as Discord's "Create a Poll" dialog does,
//! (the behaviour is in the expressions area; this file holds the types)

use super::*;
use crate::chat::{NewPoll, NewPollAnswer, Permission};

/// How long a new poll takes votes, in hours, as Discord's dialog offers:
/// from an hour to two weeks.
pub const POLL_HOURS: [u32; 7] = [1, 4, 8, 24, 72, 168, 336];
/// A day, Discord's choice until another is made.
pub const DEFAULT_DURATION: usize = 3;
/// The most answers a poll has.
pub const POLL_ANSWERS: usize = 10;
/// The longest question and answer, in characters.
pub const QUESTION_LIMIT: usize = 300;
pub const ANSWER_LIMIT: usize = 55;

/// A poll being made in the "Create a Poll" dialog, for the open Discord
/// conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PollDraft {
    pub room: String,
    pub question: String,
    pub answers: Vec<DraftAnswer>,
    /// The id the next answer added gets.
    pub next: u32,
    /// Its place in [`POLL_HOURS`].
    pub duration: usize,
    pub multiselect: bool,
    /// On its way to Discord.
    pub posting: bool,
    pub error: Option<String>,
}

/// An answer of a poll being made. Its id tells it from the others while
/// they come and go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftAnswer {
    pub id: u32,
    pub text: String,
    /// The emoji itself, or a custom one's `name:id`.
    pub emoji: Option<String>,
}

impl PollDraft {
    /// An empty poll, with two answers to fill, as Discord's dialog starts.
    pub fn new(room: String) -> Self {
        Self {
            room,
            question: String::new(),
            answers: (0..2)
                .map(|id| DraftAnswer {
                    id,
                    ..Default::default()
                })
                .collect(),
            next: 2,
            duration: DEFAULT_DURATION,
            multiselect: false,
            posting: false,
            error: None,
        }
    }

    /// What's too long to post, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        if self.question.chars().count() > QUESTION_LIMIT {
            Some("The question can be at most 300 characters.")
        } else if self
            .answers
            .iter()
            .any(|answer| answer.text.chars().count() > ANSWER_LIMIT)
        {
            Some("Answers can be at most 55 characters.")
        } else {
            None
        }
    }

    /// It has a question and an answer, none too long, and isn't on its way.
    pub fn can_post(&self) -> bool {
        !self.posting
            && !self.question.trim().is_empty()
            && self
                .answers
                .iter()
                .any(|answer| !answer.text.trim().is_empty())
            && self.problem().is_none()
    }

    /// Another answer can be added.
    pub fn can_add(&self) -> bool {
        self.answers.len() < POLL_ANSWERS
    }

    /// The poll it makes, without the answers left empty.
    pub fn poll(&self) -> NewPoll {
        NewPoll {
            question: self.question.trim().to_owned(),
            answers: self
                .answers
                .iter()
                .filter(|answer| !answer.text.trim().is_empty())
                .map(|answer| NewPollAnswer {
                    text: answer.text.trim().to_owned(),
                    emoji: answer.emoji.clone(),
                })
                .collect(),
            hours: POLL_HOURS[self.duration],
            multiselect: self.multiselect,
        }
    }
}

/// A change to the poll being made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PollEdit {
    Question(String),
    Answer {
        index: usize,
        text: String,
    },
    /// An answer's emoji, or none.
    Emoji {
        index: usize,
        emoji: Option<String>,
    },
    AddAnswer,
    RemoveAnswer(usize),
    /// Its place in [`POLL_HOURS`].
    Duration(usize),
    Multiselect(bool),
}
