//! The arms of the `Event` match for sending, editing and drafts, history, the connection and signing out.

use crate::application::prelude::{SigningIn, SigningOut};
use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for sending, editing and drafts, history, the connection and signing out. It sends this only the [`Event`]s of this group.
pub(super) trait EventsMessages {
    fn events_messages(&mut self, event: Event) -> Vec<Effect>;
}

impl EventsMessages for Application {
    fn events_messages(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Room(RoomEvent::HistoryLoaded {
                room,
                direction,
                history,
            }) => {
                if self
                    .state
                    .aside
                    .as_ref()
                    .is_some_and(|aside| aside.room == room)
                {
                    self.aside_history(direction, history);
                } else if self.state.selected.as_ref() == Some(&room) {
                    return self.history_loaded(direction, history);
                }
            }
            Event::Room(RoomEvent::SendResult { room, body, result }) => {
                if self.state.sending.as_ref() == Some(&room) {
                    self.state.sending = None;
                }
                let sent = self.sent_draft.take().unwrap_or(SentDraft::Visible(body));
                let files = std::mem::take(&mut self.sent_files);
                let reply = self.sent_reply.take();
                match result {
                    Ok(()) => {
                        self.slowmode_starts(&room);
                        if matches!(sent, SentDraft::Visible(ref text) if self.state.drafts.get(&room) == Some(text))
                        {
                            self.state.drafts.remove(&room);
                        }
                        if let Some(staged) = self.state.staged.get_mut(&room) {
                            staged.retain(|file| !files.contains(&file.path));
                        }
                        if matches!(self.state.compose.get(&room), Some(Compose::Reply { item, .. }) if Some(item) == reply.as_ref())
                        {
                            self.state.compose.remove(&room);
                        }
                        self.state.notice = None;
                    }
                    Err(error) => {
                        #[cfg(feature = "plugins")]
                        if let SentDraft::Cleared(text) = sent
                            && self.state.drafts.get(&room).is_none_or(String::is_empty)
                        {
                            self.state.drafts.insert(room, text);
                        }
                        self.state.show_error(error);
                    }
                }
            }
            Event::Room(RoomEvent::Answered { room, body, result }) => {
                return self.answered(room, body, result);
            }
            Event::Room(RoomEvent::EditResult { room, item, result }) => {
                if self.state.sending.as_ref() == Some(&room) {
                    self.state.sending = None;
                }
                match result {
                    Ok(()) => {
                        if self
                            .state
                            .edit
                            .as_ref()
                            .is_some_and(|edit| edit.room == room && edit.item == item)
                        {
                            self.state.edit = None;
                        }
                        self.state.notice = None;
                    }
                    Err(error) => self.state.show_error(error),
                }
            }
            Event::Room(RoomEvent::Forwarded {
                request,
                room,
                result,
            }) => self.forwarded(request, room, result),
            Event::Room(RoomEvent::PollPosted { room, result }) => self.poll_posted(room, result),
            Event::Room(RoomEvent::Draft { room, body }) => {
                // Text typed since opening the room wins over the saved draft.
                if self.state.drafts.get(&room).is_none_or(String::is_empty)
                    && !self.state.compose.contains_key(&room)
                {
                    self.state.drafts.insert(room, body);
                }
            }
            Event::Media(MediaEvent::Saved { room, name, result }) => {
                if self.state.selected.as_ref() == Some(&room) {
                    match result {
                        Ok(()) => self.state.show_news(format!("Saved {name}.")),
                        Err(error) => self.state.show_error(error),
                    }
                }
            }
            // Asked for just now, from the conversation or the thread beside it.
            Event::Media(MediaEvent::Copied(picture)) => match picture {
                Ok(picture) => return vec![Effect::CopyPicture(picture)],
                Err(error) => self.state.show_error(error),
            },
            Event::Account(network, AccountEvent::Trust { trusted, error }) => {
                self.state.busy = false;
                self.state.account_on_mut(network).trusted = trusted;
                self.state.notice = error.map(StatusNotice::error).or_else(|| {
                    (!trusted).then(|| StatusNotice::news("This device is still unverified. Verify it in another client or enter your recovery key."))
                });
            }
            // The session the notices speak of is the window's account's.
            Event::Account(network, AccountEvent::Sync(online)) => {
                if self.state.primary().network == network {
                    self.state.online = online;
                }
            }
            Event::Error(error) => {
                self.state.busy = false;
                self.state.show_error(error);
            }
            // The plugin system tells the application what a hook answered and
            // what a tap saw here, on the path every other event takes.
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::News(news)) => return self.plugins_news_watched(news),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Answered {
                plugin,
                call,
                answer,
            }) => self.plugins_answered(&plugin, call, answer),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Rate { plugin, note }) => self.plugins_rate(&plugin, &note),
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::SpotifyShared(now)) => self.plugins_spotify_shared(now),
            Event::Account(network, AccountEvent::LoggedOut) => return self.logged_out(network),
            Event::Account(network, AccountEvent::SignIn(progress)) => {
                return self.sign_in_progress(network, progress);
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's events here"),
        }
        vec![]
    }
}
