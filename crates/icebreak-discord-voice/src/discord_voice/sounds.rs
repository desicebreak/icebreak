//! The soundboard in a call: its sounds, playing them here and for the
//! others, the join sound, and the favourites.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use icebreak_discord_api::service::{Discord, Snapshot};
use icebreak_discord_proto::soundboard::Played;
use tokio::sync::mpsc;

use super::{LOG, session::CallSession};

/// How long the join sound may wait for the sounds to come.
const JOIN_SOUND_WAIT: Duration = Duration::from_secs(10);

/// How long a leave waits for the soundboard sounds sent before it.
pub(super) const SOUND_SEND_WAIT: Duration = Duration::from_secs(3);

/// What the soundboard's requests came to.
pub(super) enum SoundEvent {
    /// Discord's own sounds.
    Defaults(Result<Arc<[icebreak_discord_proto::soundboard::Sound]>>),
    /// The account's favourite sounds.
    Favorites(Result<Vec<String>>),
    /// Discord didn't play a sound for the others.
    Refused(String),
}

/// Asks Discord for its own sounds and the account's favourites, which come
/// as [`SoundEvent`]s, as later answers do.
pub(super) fn ask_for_sounds(
    discord: &Discord,
) -> (
    mpsc::UnboundedSender<SoundEvent>,
    mpsc::UnboundedReceiver<SoundEvent>,
) {
    let (sound_events, sounds) = mpsc::unbounded_channel();
    let (discord, events) = (discord.clone(), sound_events.clone());
    tokio::spawn(async move {
        let _ = events.send(SoundEvent::Defaults(discord.default_sounds().await));
        let _ = events.send(SoundEvent::Favorites(discord.favorite_sounds().await));
    });
    (sound_events, sounds)
}

/// When the join sound gives up waiting for its sound, if it plays at all:
/// it plays once its sound has come, as the call connects, with Nitro,
/// outside stage channels, as Discord's client does.
pub(super) fn join_sound_due(snapshot: &Snapshot, guild: &str, channel: &str) -> Option<Instant> {
    let stage = snapshot
        .servers
        .iter()
        .filter(|server| server.id == guild)
        .flat_map(|server| server.voice_channels.iter())
        .any(|found| found.id == channel && found.stage);
    (crate::soundboard::nitro(snapshot) && !stage).then(|| Instant::now() + JOIN_SOUND_WAIT)
}

impl CallSession<'_> {
    /// Whether Discord keeps this account from the soundboard: its client
    /// also keeps the soundboard from one it suppresses.
    fn server_muted(&self) -> bool {
        self.state
            .participants
            .iter()
            .any(|person| person.local && (person.server_muted || person.speaking_blocked))
    }

    /// Plays the join sound once its sound has come, or gives up on it.
    pub(super) fn play_join_sound(&mut self) {
        let Some(until) = self.join_sound else { return };
        let snapshot = self.discord_states.borrow().clone();
        let server_muted = self.server_muted();
        let found = crate::soundboard::join_sound(&snapshot, self.guild).map(|join| {
            self.soundboard
                .find(&snapshot, &self.me, self.guild, &self.channel, &join.sound)
                .filter(|sound| sound.guild == join.guild)
        });
        match found {
            // None chosen, or not to be played here.
            None => self.join_sound = None,
            Some(Some(sound)) => {
                self.join_sound = None;
                if !self.state.deafened && !server_muted {
                    self.soundboard.play(
                        self.discord,
                        &self.hearing,
                        &sound.id,
                        sound.volume * crate::soundboard::gain(&snapshot),
                    );
                    let (discord, channel) = (self.discord.clone(), self.channel.clone());
                    tokio::spawn(async move {
                        if let Err(error) = discord.play_join_sound(&channel).await {
                            tracing::warn!(target: LOG, error = format!("{error:#}"), "Discord didn't play the join sound");
                        }
                    });
                }
            }
            Some(None) if Instant::now() > until => {
                tracing::info!(target: LOG, "the join sound's sound didn't come; not playing it");
                self.join_sound = None;
            }
            Some(None) => {}
        }
    }

    /// Plays a sound here and has Discord play it for the others.
    pub(super) fn send_sound(&mut self, id: &str) {
        let server_muted = self.server_muted();
        let found = self.soundboard.find(
            &self.discord_states.borrow(),
            &self.me,
            self.guild,
            &self.channel,
            id,
        );
        if let Some(sound) = found.filter(|_| !self.state.deafened && !server_muted) {
            let gain = crate::soundboard::gain(&self.discord_states.borrow());
            self.soundboard
                .play(self.discord, &self.hearing, &sound.id, sound.volume * gain);
            let (discord, channel, events) = (
                self.discord.clone(),
                self.channel.clone(),
                self.sound_events.clone(),
            );
            self.sending_sounds.retain(|sent| !sent.is_finished());
            self.sending_sounds.push(tokio::spawn(async move {
                if let Err(error) = discord.send_sound(&channel, &sound).await {
                    tracing::warn!(target: LOG, error = format!("{error:#}"), "Discord didn't play a soundboard sound");
                    let _ = events.send(SoundEvent::Refused(format!(
                        "Discord didn't play {}: {error}",
                        sound.name
                    )));
                }
            }));
        }
    }

    pub(super) fn preview_sound(&self, id: &str) {
        let snapshot = self.discord_states.borrow().clone();
        if let Some(sound) =
            self.soundboard
                .find(&snapshot, &self.me, self.guild, &self.channel, id)
        {
            self.soundboard.play(
                self.discord,
                &self.hearing,
                &sound.id,
                sound.volume * crate::soundboard::gain(&snapshot),
            );
        }
    }

    pub(super) fn favorite_sound(&mut self, id: &str, favorite: bool) {
        if let Some(favorites) = self.soundboard.favorite(id, favorite) {
            let (discord, events) = (self.discord.clone(), self.sound_events.clone());
            tokio::spawn(async move {
                if let Err(error) = discord.set_favorite_sounds(&favorites).await {
                    tracing::warn!(target: LOG, error = format!("{error:#}"), "could not change the favourite sounds");
                    let _ = events.send(SoundEvent::Refused(format!(
                        "Couldn't change your favorite sounds: {error}"
                    )));
                }
            });
        }
    }

    /// What the soundboard's requests came to.
    pub(super) fn on_sound(&mut self, event: SoundEvent) {
        match event {
            SoundEvent::Defaults(Ok(defaults)) => self.soundboard.set_defaults(defaults),
            SoundEvent::Defaults(Err(error)) => {
                tracing::warn!(target: LOG, error = format!("{error:#}"), "could not list Discord's soundboard sounds");
            }
            SoundEvent::Favorites(Ok(favorites)) => self.soundboard.set_favorites(favorites),
            SoundEvent::Favorites(Err(error)) => {
                tracing::warn!(target: LOG, error = format!("{error:#}"), "could not read the favourite sounds");
            }
            SoundEvent::Refused(error) => {
                self.state.error = Some(error);
                self.send_state();
            }
        }
    }

    /// Someone else played a sound here, unless muted for the soundboard;
    /// this account's own played as it was sent.
    pub(super) fn on_sound_played(&self, played: &Played) {
        if played.channel == self.channel
            && played.user != self.me
            && !self.state.deafened
            && !icebreak_audio::volume::soundboard_muted(&played.user)
        {
            let gain = crate::soundboard::gain(&self.discord_states.borrow());
            self.soundboard.play(
                self.discord,
                &self.hearing,
                &played.sound,
                played.volume * gain,
            );
        }
    }
}
