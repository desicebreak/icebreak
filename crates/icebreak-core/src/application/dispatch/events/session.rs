//! The `Event`s for interactions, voice, connecting, pictures, typing and the timeline: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_conversation::call_sounds;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::prelude::*;
use icebreak_model::chat::share_list;

/// The arms of the `match` in `mod.rs` for interactions, voice, connecting, pictures, typing and the timeline. It sends this only the [`Event`]s of this group.
pub(super) trait EventsSession {
    fn events_session(&mut self, event: Event) -> Vec<Effect>;
}

impl EventsSession for Application {
    fn events_session(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Apps(AppsEvent::InteractionModal(modal)) => self.open_interaction_modal(modal),
            Event::Apps(AppsEvent::InteractionFailed { nonce, reason }) => {
                self.interaction_answered(&nonce, Some(reason), false);
            }
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Slot(output)) => {
                if let Some(slots) = &mut self.state.plugin_slots {
                    slots.apply(output);
                }
            }
            Event::Apps(AppsEvent::InteractionSucceeded(nonce)) => {
                self.interaction_answered(&nonce, None, false);
            }
            Event::Apps(AppsEvent::InteractionSettled(nonce)) => {
                self.interaction_answered(&nonce, None, true);
            }
            // Phase 1 of the bot commands: application/commands.rs.
            Event::Apps(AppsEvent::InteractionCreated { .. })
            | Event::Apps(AppsEvent::CommandIndex { .. })
            | Event::Apps(AppsEvent::CommandIndexChanged { .. })
            | Event::Apps(AppsEvent::AutocompleteChoices { .. }) => {
                return self.command_event(event);
            }
            Event::Voice(state) => {
                let sounds = call_sounds(&self.state.voice, &state);
                // Someone moved the call to another channel, as a bot does
                // from one that makes rooms: its view goes along.
                if let (Some(from), Some(to)) = (&self.state.voice.room, &state.room)
                    && from != to
                    && self.state.voice.active()
                    && self.state.selected.as_ref() == Some(from)
                {
                    self.pending_open = Some(to.clone());
                }
                // The call a stream waited for failed to join, or was left.
                if let Some((room, _)) = &self.state.pending_watch
                    && self.state.voice.room.as_ref() == Some(room)
                    && state.room.as_ref() != Some(room)
                {
                    self.state.pending_watch = None;
                }
                // The same for a video call's camera.
                if let Some(room) = &self.state.pending_camera
                    && self.state.voice.room.as_ref() == Some(room)
                    && state.room.as_ref() != Some(room)
                {
                    self.state.pending_camera = None;
                }
                // What the call is now, before the state takes it: a plugin is
                // told when the call, its mute or its people change.
                #[cfg(feature = "plugins")]
                let before = std::mem::take(&mut self.state.voice);
                #[cfg(feature = "plugins")]
                self.plugins_voice(&before, &state);
                self.state.voice = state;
                // The call's own cameras, then those plugins hide taken out.
                #[cfg(feature = "plugins")]
                self.plugins_hide_video(true);
                let mut effects = sounds;
                effects.extend(self.watch_when_connected());
                effects.extend(self.film_when_connected());
                return effects;
            }
            Event::Account(AccountEvent::Connected {
                user,
                trusted,
                storage,
            }) => {
                #[cfg(feature = "plugins")]
                let told = user.clone();
                self.state.account = Some(user);
                #[cfg(feature = "plugins")]
                self.plugins_account_ready(&told, trusted);
                self.state.trusted = trusted;
                self.state.storage = Some(storage);
                self.state.busy = false;
                self.state.notice = None;
            }
            Event::Account(AccountEvent::Rooms(index)) => {
                // Those that didn't change stay shared with the state's.
                share_list(&mut self.matrix_rooms, index.rooms);
                share_list(&mut self.matrix_servers, index.servers);
                return self.show_lists();
            }
            Event::Media(MediaEvent::Image {
                request,
                room,
                item,
                index,
                picture,
            }) => {
                // The room it came from: the selected one, or the thread
                // beside it.
                if self.state.room_of(&item) == Some(&room)
                    && let Some(viewer) = &mut self.state.viewer
                    && viewer.item == item
                    && viewer.request == request
                {
                    viewer.pictures.insert(index, Some(picture));
                }
            }
            Event::Media(MediaEvent::Picture { url, picture }) => {
                if self.requested_pictures.contains(&url) {
                    self.keep_picture(url, picture);
                }
            }
            Event::Media(MediaEvent::Video(video)) => {
                self.state.video = video.filter(|video| self.state.shows_room(&video.room));
            }
            Event::Media(MediaEvent::VoiceMessage(playback)) => {
                // One that played to its end, for a plugin's loop: it was
                // playing, and comes back stopped at its start.
                #[cfg(feature = "plugins")]
                let ended = match (&self.state.voice_message, &playback) {
                    (Some(was), Some(now)) => {
                        was.playing
                            && was.item == now.item
                            && !now.playing
                            && !now.loading
                            && now.position_ms == 0
                            && now.error.is_none()
                    }
                    _ => false,
                };
                self.state.voice_message =
                    playback.filter(|playback| self.state.shows_room(&playback.room));
                // A plugin's loop starts it again (`ui.media_options`
                // `voice_loop`).
                #[cfg(feature = "plugins")]
                if ended
                    && self.plugin_media().voice_loop == Some(true)
                    && let Some(item) = self
                        .state
                        .voice_message
                        .as_ref()
                        .map(|playback| playback.item.clone())
                {
                    return self.toggle_voice_message(item);
                }
            }
            // Do Not Disturb holds back message notifications, as in Discord.
            // A plugin that gates notifications hears of it first, even in
            // Do Not Disturb, which it may show through.
            #[cfg(feature = "plugins")]
            Event::Plugin(PluginEvent::Presence { id, activities }) => {
                return self.plugins_activities(id, activities);
            }
            #[cfg(feature = "plugins")]
            Event::Notify(notification) if self.plugins_gate_notifications() => {
                return self.plugins_hold_alert(notification);
            }
            Event::Notify(_) if self.state.do_not_disturb() => {}
            Event::Notify(notification) => return vec![Effect::Notify(self.alert(notification))],
            Event::Room(RoomEvent::Typing { room, names }) => {
                // A Discord DM's id names it; a Matrix room says it's one,
                // and counts only while it's open: Matrix says who types
                // only there, so a late word for a room closed since would
                // never be taken back.
                let direct = match discord::parse_room(&room) {
                    Some((guild, _)) => guild == discord::DM_GUILD,
                    None => {
                        self.state.selected.as_deref() == Some(room.as_str())
                            && self
                                .state
                                .rooms
                                .iter()
                                .any(|known| known.id == room && known.direct)
                    }
                };
                if !direct || names.is_empty() {
                    self.state.typing_dms.remove(&room);
                } else if !self.state.typing_dms.contains(&room) {
                    self.state.typing_dms.insert(room.clone());
                }
                if names.is_empty() {
                    self.state.typing.remove(&room);
                } else {
                    self.state.typing.insert(room, names);
                }
            }
            #[cfg(feature = "discord")]
            Event::Account(AccountEvent::DiscordSnapshot(snapshot)) => {
                let _span =
                    tracing::debug_span!(target: "icebreak::account_view", "apply").entered();
                let started = std::time::Instant::now();
                let effects = self.show_snapshot(snapshot);
                tracing::debug!(
                    target: "icebreak::account_view",
                    micros = started.elapsed().as_micros() as u64,
                    "applied"
                );
                return effects;
            }
            Event::Room(RoomEvent::Timeline { room, messages })
                if self
                    .state
                    .aside
                    .as_ref()
                    .is_some_and(|aside| aside.room == room) =>
            {
                return self.aside_timeline(messages);
            }
            Event::Room(RoomEvent::Timeline { room, messages }) => {
                // A window on its way replaces what showed before.
                if self.state.selected.as_ref() == Some(&room) && !self.focusing {
                    // A backend can drop its oldest messages, as Discord does
                    // after missing many; what came before them loads again.
                    if let Some(first) = self.state.messages.first()
                        && !messages.iter().any(|message| message.item == first.item)
                    {
                        self.state.history_start = false;
                    }
                    self.state.room_ready = true;
                    // A plugin that asked for `messages.retain` wants a row the
                    // backend dropped kept, flagged, so the person sees what
                    // went and can read what the plugin kept of it.
                    //
                    // What an earlier run kept of this conversation comes back
                    // too, and what is newly kept is written down for the next.
                    #[cfg(feature = "plugins")]
                    let messages = if self
                        .state
                        .plugins
                        .as_ref()
                        .is_some_and(|plugins| plugins.retains())
                    {
                        let kept = icebreak_app_state::plugins::retention::keep(
                            messages,
                            self.messages_made(),
                        );
                        let mut at = std::mem::take(&mut self.state.retained_at);
                        let kept = match self.state.plugins.as_mut() {
                            Some(plugins) => plugins.retained.restore(&room, kept, &mut at),
                            None => kept,
                        };
                        // When each newly kept row went, for its tag.
                        let now = icebreak_text::clock::now_ms();
                        for message in kept.iter().filter(|message| message.deleted) {
                            at.entry(message.item.clone()).or_insert(now);
                        }
                        if let Some(plugins) = self.state.plugins.as_mut() {
                            plugins.retained.remember(&room, &kept, &at);
                        }
                        self.state.retained_at = at;
                        kept
                    } else {
                        messages
                    };
                    self.state.messages = self.without_blocked(Arc::new(messages));
                    self.show_sent_commands();
                    let mut effects = self.place_unread();
                    effects.extend(self.seek());
                    effects.extend(self.read_latest());
                    return effects;
                }
            }
            Event::Room(RoomEvent::RoomError { room, message }) => {
                if self.state.selected.as_ref() == Some(&room)
                    || self
                        .state
                        .aside
                        .as_ref()
                        .is_some_and(|aside| aside.room == room)
                {
                    self.state.notice = Some(message);
                }
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's events here"),
        }
        vec![]
    }
}
