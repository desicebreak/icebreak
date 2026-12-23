//! Discord polls: making one, as Discord's "Create a Poll" dialog does,
//! voting, and closing this account's poll before its time, once asked to
//! make sure. Who voted shows in the Reactions window; see `reactions`.

use crate::prelude::*;
use crate::*;
use icebreak_model::chat::Permission;

/// What the window asks of this area.
pub trait PollsQueries {
    /// Whether a poll can be made in the open conversation: a Discord DM or
    /// channel this account may write in, and in a server, post polls.
    fn can_create_polls(&self) -> bool;
}

#[doc(hidden)]
pub trait PollsActions {
    /// Open the "Create a Poll" dialog for the open conversation.
    fn open_poll_draft(&mut self) -> Vec<Effect>;
    fn edit_poll(&mut self, edit: PollEdit) -> Vec<Effect>;
    /// Post the poll being made. The dialog closes once Discord has it.
    fn post_poll(&mut self) -> Vec<Effect>;
    fn poll_posted(&mut self, room: String, result: Result<(), String>);
    /// Vote for `answers` of the poll in `item` in place of this account's
    /// vote, or take it back with none.
    fn vote(&mut self, item: String, answers: Vec<u64>) -> Vec<Effect>;
    /// Ask to make sure before closing this account's poll in `item`.
    fn ask_end_poll(&mut self, item: String) -> Vec<Effect>;
    /// Close the poll asked about now.
    fn end_poll(&mut self) -> Vec<Effect>;
}

impl PollsQueries for Application {
    fn can_create_polls(&self) -> bool {
        self.state.conversation_that(|_| true).is_some_and(|room| {
            room.capabilities.contains(Capability::Polls)
                && self.state.discord().online
                && self.state.forum().is_none()
                && self.state.can_write_in(&room.id)
                && (room.direct || self.may(&room.id, Permission::SendPolls))
        })
    }
}

impl PollsActions for Application {
    fn open_poll_draft(&mut self) -> Vec<Effect> {
        if self.can_create_polls()
            && let Some(room) = self.state.selected.clone()
        {
            self.state.poll_draft = Some(PollDraft::new(room));
        }
        vec![]
    }

    fn edit_poll(&mut self, edit: PollEdit) -> Vec<Effect> {
        let Some(draft) = &mut self.state.poll_draft else {
            return vec![];
        };
        if draft.posting {
            return vec![];
        }
        draft.error = None;
        match edit {
            PollEdit::Question(text) => draft.question = text,
            PollEdit::Answer { index, text } => {
                if let Some(answer) = draft.answers.get_mut(index) {
                    answer.text = text;
                }
            }
            PollEdit::Emoji { index, emoji } => {
                if let Some(answer) = draft.answers.get_mut(index) {
                    answer.emoji = emoji.filter(|emoji| !emoji.is_empty());
                }
            }
            PollEdit::AddAnswer if draft.can_add() => {
                draft.answers.push(DraftAnswer {
                    id: draft.next,
                    ..Default::default()
                });
                draft.next += 1;
            }
            PollEdit::AddAnswer => {}
            // One answer stays to fill.
            PollEdit::RemoveAnswer(index)
                if draft.answers.len() > 1 && index < draft.answers.len() =>
            {
                draft.answers.remove(index);
            }
            PollEdit::RemoveAnswer(_) => {}
            PollEdit::Duration(index) if index < POLL_HOURS.len() => draft.duration = index,
            PollEdit::Duration(_) => {}
            PollEdit::Multiselect(on) => draft.multiselect = on,
        }
        vec![]
    }

    fn post_poll(&mut self) -> Vec<Effect> {
        let preview = self.state.preview;
        let Some(draft) = &mut self.state.poll_draft else {
            return vec![];
        };
        if !draft.can_post() {
            return vec![];
        }
        if preview {
            self.state.poll_draft = None;
            return vec![];
        }
        draft.posting = true;
        let (room, poll) = (draft.room.clone(), draft.poll());
        let mut effects = self.show_present_of(&room);
        effects.push(Effect::Backend(Command::Room(RoomCommand::SendPoll {
            room,
            poll,
        })));
        effects
    }

    fn poll_posted(&mut self, room: String, result: Result<(), String>) {
        let Some(draft) = &mut self.state.poll_draft else {
            return;
        };
        if draft.room != room || !draft.posting {
            return;
        }
        match result {
            Ok(()) => self.state.poll_draft = None,
            Err(error) => {
                draft.posting = false;
                draft.error = Some(error);
            }
        }
    }

    fn vote(&mut self, item: String, answers: Vec<u64>) -> Vec<Effect> {
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        let now = icebreak_text::clock::now_ms() / 1000;
        let Some(poll) = self
            .state
            .message(&item)
            .and_then(|message| message.poll.as_ref())
        else {
            return vec![];
        };
        let known = answers
            .iter()
            .all(|answer| poll.answers.iter().any(|known| known.id == *answer));
        if poll.closed(now) || !known || (answers.len() > 1 && !poll.multiselect) {
            return vec![];
        }
        if self.state.preview {
            self.update_sample(&room, &item, |message| {
                for answer in message.poll.iter_mut().flat_map(|poll| &mut poll.answers) {
                    let mine = answers.contains(&answer.id);
                    if mine != answer.mine {
                        answer.mine = mine;
                        answer.votes = if mine {
                            answer.votes + 1
                        } else {
                            answer.votes.saturating_sub(1)
                        };
                    }
                }
            });
            return vec![];
        }
        vec![Effect::Backend(Command::Room(RoomCommand::Vote {
            room,
            item,
            answers,
        }))]
    }

    fn ask_end_poll(&mut self, item: String) -> Vec<Effect> {
        let now = icebreak_text::clock::now_ms() / 1000;
        if self
            .state
            .message(&item)
            .and_then(|message| message.poll.as_ref())
            .is_some_and(|poll| poll.can_end && !poll.closed(now))
        {
            self.state.confirm_end_poll = Some(item);
        }
        vec![]
    }

    fn end_poll(&mut self) -> Vec<Effect> {
        let Some(item) = self.state.confirm_end_poll.take() else {
            return vec![];
        };
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        if self.state.preview {
            self.update_sample(&room, &item, |message| {
                if let Some(poll) = &mut message.poll {
                    poll.finalized = true;
                    poll.can_end = false;
                }
            });
            return vec![];
        }
        vec![Effect::Backend(Command::Room(RoomCommand::EndPoll {
            room,
            item,
        }))]
    }
}
