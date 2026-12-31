//! The `Action`s for signing in, calls, friends, pins and unreads: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_state::state::prelude::*;
use icebreak_model::voice::Phase;
use icebreak_protocol::backend::Which;

/// The arms of the `match` in `mod.rs` for signing in, calls, friends, pins and unreads. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsSession {
    fn actions_session(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsSession for Application {
    fn actions_session(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::AddAccount(network) => self.add_account(network),
            Action::SignInAnswer(answers) => self.sign_in_answer(answers),
            Action::CancelSignIn => self.cancel_sign_in(),
            Action::SwitchAccount(network, id) => self.switch_account(network, id),
            Action::RemoveAccount(network, id) => self.remove_account(network, id),
            Action::Restore => {
                if self.state.busy || self.state.primary().signed_in.is_some() || self.state.preview
                {
                    vec![]
                } else {
                    self.start(Which::Saved)
                }
            }
            Action::Recover(key) => self.recover(key),
            Action::RefreshTrust => {
                if self.state.busy || self.state.preview || self.state.primary().signed_in.is_none()
                {
                    return vec![];
                }
                self.state.busy = true;
                vec![Effect::Backend(Command::Account(
                    AccountCommand::RefreshTrust,
                ))]
            }
            Action::RetrySync => {
                if self.state.busy || self.state.preview {
                    return vec![];
                }
                // Each account that is offline tries again.
                let mut effects = vec![];
                if self.state.discord().linked && !self.state.discord().online {
                    effects.push(Effect::Backend(Command::Account(AccountCommand::Reconnect)));
                }
                if self.state.primary().signed_in.is_some() {
                    effects.push(Effect::Backend(Command::Account(AccountCommand::RetrySync)));
                }
                effects
            }
            Action::Logout => self.logout(),
            Action::Preview => self.start_preview(),
            Action::RequestJoinVoice(id) => self.request_join_voice(id),
            Action::StartVideoCall(id) => self.request_video_call(id),
            Action::NavigateBack => self.walk_history(true),
            Action::NavigateForward => self.walk_history(false),
            Action::LoadCallRegions => {
                if !self.state.discord().online
                    || self.state.call_regions.as_ref().is_some_and(Result::is_ok)
                {
                    return vec![];
                }
                self.state.call_regions = None;
                vec![Effect::Backend(Command::Room(RoomCommand::CallRegions))]
            }
            Action::SetCallRegion { room, region } => {
                let eligible = self.state.discord().online
                    && self.state.voice.phase == Phase::Connected
                    && self.state.voice.room.as_ref() == Some(&room)
                    && self.state.rooms.iter().any(|known| {
                        known.id == room
                            && known.direct
                            && known.call_region.as_deref() != Some(&region)
                    })
                    && self
                        .state
                        .call_regions
                        .as_ref()
                        .and_then(|known| known.as_ref().ok())
                        .is_some_and(|known| known.iter().any(|known| known.id == region));
                if !eligible {
                    return vec![];
                }
                vec![Effect::Backend(Command::Room(RoomCommand::SetCallRegion {
                    room,
                    region,
                }))]
            }
            Action::AcceptCall(id) => self.accept_call(id),
            Action::DeclineCall(room) => {
                vec![Effect::Backend(Command::Room(RoomCommand::DeclineCall {
                    room,
                }))]
            }
            // Discord takes no request to someone blocked.
            Action::Befriend(user) => match self.state.relation(&user) {
                Relation::Stranger | Relation::Incoming if !self.state.is_blocked(&user) => {
                    vec![Effect::Backend(Command::People(PeopleCommand::Friend {
                        user,
                        add: true,
                    }))]
                }
                _ => vec![],
            },
            Action::RemoveFriendRequest(user) => match self.state.relation(&user) {
                Relation::Incoming | Relation::Outgoing => {
                    vec![Effect::Backend(Command::People(PeopleCommand::Friend {
                        user,
                        add: false,
                    }))]
                }
                _ => vec![],
            },
            Action::Pin { room, pinned } => self.pin(room, pinned),
            Action::SetPinned(pinned) => {
                self.state.pinned = pinned;
                self.state.people_changed();
                vec![]
            }
            Action::CloseDm(room) => self.close_dm(room),
            Action::ShowPins(shown) => self.show_pins(shown),
            Action::Peek(room) => self.peek(room),
            Action::Prefetch {
                place: Ahead::Image { item, index },
                ..
            } => self.view_ahead(&item, index),
            Action::Prefetch { place, sure } => self.prefetch(&place, sure),
            Action::RoomsInView(rooms) => self.rooms_in_view(rooms),
            Action::ShowOpening => self.show_opening(),
            Action::LoadUnreads(rooms) => self.load_unreads(rooms),
            Action::UndoMarkRead {
                room,
                last_read,
                mentions,
            } => self.undo_mark_read(room, &last_read, mentions),
            Action::ForgetUnreads => {
                self.state.unreads.clear();
                vec![]
            }
            Action::LoadRecentMentions(query) => self.load_recent_mentions(query),
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
