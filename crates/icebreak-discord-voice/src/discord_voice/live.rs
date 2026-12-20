//! What Discord's gateway says during a call: the soundboard, the streams,
//! a join elsewhere, and moves to another channel or voice server.

use std::time::Duration;

use anyhow::{Result, bail};
use icebreak_discord_api::service::{Live, VoiceServer};

use super::{
    LOG, moved_to,
    session::{CallSession, Flow},
    voice_server_host,
};

/// How long connecting to the voice server a call moved to may take.
const MOVE_TIMEOUT: Duration = Duration::from_secs(15);

impl CallSession<'_> {
    /// One of Discord's events: it ends the call when this account joined
    /// on another client, and fails it when the call can't follow a move.
    pub(super) async fn on_live(&mut self, event: Live) -> Result<Flow> {
        match event {
            Live::SoundboardSounds { guild, sounds } => self.soundboard.set_server(guild, sounds),
            Live::SoundboardSound(sound) => self.soundboard.changed(sound),
            Live::SoundboardSoundDeleted { guild, sound } => {
                self.soundboard.deleted(&guild, &sound);
            }
            Live::FavoriteSounds(favorites) => self.soundboard.set_favorites(favorites),
            Live::SoundPlayed(played) => self.on_sound_played(&played),
            // Joined on another client, which takes the call over, as in
            // Discord. Leaving sends nothing then.
            Live::VoiceElsewhere { .. } => {
                tracing::info!(target: LOG, "joined voice on another client; ending the call here");
                return Ok(Flow::Leave);
            }
            Live::StreamUpdated {
                stream_key,
                viewers,
                ..
            } => self.on_stream_updated(&stream_key, viewers),
            Live::StreamEnded { stream_key, reason } => {
                self.on_stream_ended(&stream_key, reason.as_deref());
            }
            // Someone moved this account to another channel of the server;
            // Discord names its voice server next.
            Live::VoiceChannel {
                guild: moved,
                channel: to,
            } if moved == self.guild && to != self.channel => self.on_channel_moved(to),
            // Discord moved the call to another voice server: the call
            // carries on there.
            Live::VoiceMoved {
                guild: moved,
                server: next,
            } if moved == self.guild => self.on_server_moved(next).await?,
            // Or a stream this account shares or watches.
            Live::StreamMoved(next) => self.on_stream_moved(&next),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn on_channel_moved(&mut self, to: String) {
        self.channel = to;
        moved_to(
            self.state,
            &self.discord_states.borrow(),
            self.guild,
            &self.channel,
        );
        self.send_state();
        // Those connected in the last channel aren't in this one; the call's
        // connection there says who is.
        self.discord.heard_in_call(self.guild, &self.channel, &[]);
        self.heard = self.connected.changes();
    }

    async fn on_server_moved(&mut self, next: VoiceServer) -> Result<()> {
        if next.endpoint != self.server.endpoint
            || next.token != self.server.token
            || next.session_id != self.server.session_id
        {
            tracing::info!(target: LOG, "Discord moved the call to another voice server");
            match tokio::time::timeout(MOVE_TIMEOUT, self.call.move_to(&next, &self.channel)).await
            {
                Ok(Ok(())) => {
                    self.state.server_host = Some(voice_server_host(&next.endpoint).into());
                    self.server = next;
                    self.send_state();
                }
                Ok(Err(error)) => {
                    tracing::warn!(target: LOG, error = format!("{error:#}"), "could not follow the call to its new voice server");
                    bail!(
                        "Discord moved the call to another voice server, and Icebreak couldn't connect to it. Join again."
                    );
                }
                Err(_) => bail!(
                    "Discord moved the call to another voice server, which took too long to answer. Join again."
                ),
            }
        }
        Ok(())
    }
}
