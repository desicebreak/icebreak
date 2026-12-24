//! A connected Discord call: [`CallSession`] holds what the call keeps, and
//! [`CallSession::run`] hands each thing that happens to its method until
//! the call ends, then leaves.

use std::{
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use icebreak_discord_api::service::{Discord, Live, Snapshot, Status, VoiceServer};
use icebreak_discord_proto::ready::PRIVATE;
use icebreak_discord_voice_net::{
    call_stats::CallStats,
    voice::{Call as DiscordCall, Connected, Microphone, Track},
};
use tokio::{
    sync::{broadcast, mpsc, watch},
    task::JoinHandle,
};

use super::{
    IDLE_NOTE, LOG, call_name,
    commands::open_discord_speakers,
    idle, idle_wait,
    participants::discord_participants,
    ringing::{Ringing, rung},
    sounds::{SOUND_SEND_WAIT, SoundEvent},
    streams::{Share, Starting, next_report, started},
    voice_server_host,
    watching::{Watch, watch_event},
};
use crate::{
    discord_audio::{Capture, Hearing, MicrophoneThread, Reverse, Speakers},
    discord_video::{Filming, Watching as Cameras},
    soundboard::Soundboard,
};
use icebreak_audio::{audio_io::FullSpeed, ring::Ringer};
use icebreak_media::{
    camera::{self, Opening},
    voice_devices::Chosen,
};
use icebreak_model::voice::{
    CameraPhase, Command, Link, LinkStats, Phase, Quality, SharePhase, State, StreamStats,
    WatchStats,
};

/// Inputs to `discord_participants`; rebuilding is skipped when unchanged.
pub(super) struct ParticipantsKey {
    snapshot: std::sync::Weak<Snapshot>,
    channel: String,
    muted: bool,
    deafened: bool,
    sharing_phase: Option<SharePhase>,
    filming: bool,
    talking: bool,
    speaking: Vec<u64>,
}

/// How long the call's details show a shared screen's last report: the
/// worker sends one each second while the stream is live.
const SENDING_STALE: Duration = Duration::from_secs(3);

/// Whether the call goes on after something happened in it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use]
pub(super) enum Flow {
    Continue,
    /// The call ends here, as the user or Discord asked: it leaves, with
    /// no error.
    Leave,
}

/// A Discord call once connected, until it's left: what the voice runner
/// lends it, and what it keeps. Its fields drop in the order they're
/// declared, once [`CallSession::leave`] has stopped what needs stopping.
pub(super) struct CallSession<'a> {
    pub(super) discord: &'a Discord,
    pub(super) guild: &'a str,
    pub(super) state: &'a mut State,
    pub(super) commands: &'a mut mpsc::UnboundedReceiver<Command>,
    pub(super) snapshots: &'a watch::Sender<State>,
    pub(super) remembered: Option<&'a Path>,
    /// Playing the call, from once it connects until it ends.
    pub(super) speakers: Option<Speakers>,
    pub(super) link: Arc<CallStats>,
    /// Who the voice server says is connected, which goes to the gateway's
    /// snapshots, and the last change of it they heard.
    pub(super) connected: Arc<Connected>,
    pub(super) heard: u64,
    pub(super) ticks: tokio::time::Interval,
    pub(super) volumes: watch::Receiver<u64>,
    /// Alone in a one-to-one call since the last time this became so, and
    /// the call ends when `alone_until` comes.
    pub(super) by_myself: bool,
    pub(super) alone_until: Pin<Box<tokio::time::Sleep>>,
    /// When the join sound stops waiting for its sound to come, until it
    /// plays or gives up.
    pub(super) join_sound: Option<Instant>,
    pub(super) sounds: mpsc::UnboundedReceiver<SoundEvent>,
    pub(super) sound_events: mpsc::UnboundedSender<SoundEvent>,
    /// The soundboard sounds sent to Discord and not yet answered, which a
    /// leave waits for.
    pub(super) sending_sounds: Vec<JoinHandle<()>>,
    pub(super) soundboard: Soundboard,
    /// How the shared screen last said it goes out, and the watched stream
    /// how it comes in, and when.
    pub(super) receiving: Arc<Mutex<Option<(Instant, WatchStats)>>>,
    pub(super) sending: Arc<Mutex<Option<(Instant, StreamStats)>>>,
    /// Discord wouldn't ring them, which the call says until someone comes.
    pub(super) unrung: bool,
    /// Ringing the others while they haven't come, with the ringback heard
    /// meanwhile.
    pub(super) ringback: Option<Ringer>,
    pub(super) ringing: Ringing,
    pub(super) watches: Vec<Watch>,
    pub(super) starting: Starting,
    pub(super) share: Option<Share>,
    pub(super) cameras: Cameras,
    pub(super) opening: Opening,
    pub(super) filming: Option<Filming>,
    pub(super) microphone_thread: MicrophoneThread,
    pub(super) capture: Option<Capture>,
    pub(super) track: Track,
    pub(super) microphone: Microphone,
    pub(super) reverse: Reverse,
    pub(super) played: std::sync::mpsc::SyncSender<Vec<i16>>,
    pub(super) _full_speed: FullSpeed,
    pub(super) server: VoiceServer,
    pub(super) call: DiscordCall,
    /// Where this account is, which someone such as a bot may move it from.
    pub(super) channel: String,
    pub(super) live: broadcast::Receiver<Live>,
    pub(super) hearing: Arc<Hearing>,
    pub(super) endings: mpsc::UnboundedReceiver<String>,
    pub(super) me: String,
    pub(super) discord_states: watch::Receiver<Arc<Snapshot>>,
    pub(super) participants_key: Option<ParticipantsKey>,
}

impl CallSession<'_> {
    /// Runs the call until it's left or fails, then leaves it.
    pub(super) async fn run(mut self) -> Result<()> {
        let result = self.connected().await;
        self.speakers = None;
        self.leave(result).await
    }

    /// Shows the call connected, then waits on everything it hears from.
    async fn connected(&mut self) -> Result<()> {
        self.speakers = Some(open_discord_speakers(
            self.state,
            &self.played,
            &self.hearing,
        )?);
        Chosen::write(self.remembered, self.state);
        self.state.can_film = cfg!(any(target_os = "linux", windows));
        // Phones have no screen capture here yet.
        self.state.can_share = !cfg!(any(target_os = "ios", target_os = "android"));
        self.state.phase = Phase::Connected;
        self.state.server_host = Some(voice_server_host(&self.server.endpoint).into());
        self.state.link = Some(Link::new({
            let (link, sending, receiving) = (
                self.link.clone(),
                self.sending.clone(),
                self.receiving.clone(),
            );
            move || {
                let read = link.read();
                let sending = sending
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let receiving = receiving
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                LinkStats {
                    pings: read.pings.into(),
                    loss: read.loss,
                    privacy_code: read.privacy_code,
                    // The worker says each second while the stream is live.
                    stream: sending
                        .as_ref()
                        .filter(|(said, _)| said.elapsed() < SENDING_STALE)
                        .map(|(_, stats)| stats.clone()),
                    // And while a stream is watched.
                    watching: receiving
                        .as_ref()
                        .filter(|(said, _)| said.elapsed() < SENDING_STALE)
                        .map(|(_, stats)| stats.clone()),
                }
            }
        }));
        self.ring_others();
        loop {
            self.refresh();
            let flow = tokio::select! {
                command = self.commands.recv() => self.on_command(command),
                result = camera::opened(&mut self.opening) => { self.on_camera(result); Flow::Continue }
                report = next_report(&mut self.share) => { self.on_report(report); Flow::Continue }
                result = started(&mut self.starting) => { self.on_started(result); Flow::Continue }
                result = rung(&mut self.ringing) => { self.on_rung(result); Flow::Continue }
                Some(event) = self.sounds.recv() => { self.on_sound(event); Flow::Continue }
                Ok(()) = self.volumes.changed() => { Watch::volume(&mut self.watches); Flow::Continue }
                (at, event) = watch_event(&mut self.watches) => { self.on_watch(at, event); Flow::Continue }
                Ok(event) = self.live.recv() => self.on_live(event).await?,
                Some(reason) = self.endings.recv() => on_disconnected(&reason)?,
                () = &mut self.alone_until, if self.by_myself => self.on_alone(),
                changed = self.discord_states.changed() => { self.on_snapshot(changed.is_ok())?; Flow::Continue }
                () = self.cameras.shown.notified() => Flow::Continue,
                _ = self.ticks.tick() => Flow::Continue,
            };
            if flow == Flow::Leave {
                return Ok(());
            }
        }
    }

    /// Brings what the call shows and does up to date with Discord's
    /// snapshot and the call's connection, before waiting again.
    fn refresh(&mut self) {
        if self.connected.changes() != self.heard {
            let (changes, users) = self.connected.read();
            self.heard = changes;
            self.discord
                .heard_in_call(self.guild, &self.channel, &users);
        }
        let idle_now = idle(&self.discord_states.borrow(), self.guild, &self.channel);
        if idle_now && !self.by_myself {
            self.alone_until
                .as_mut()
                .reset(tokio::time::Instant::now() + idle_wait());
        }
        self.by_myself = idle_now;
        let talking = self.capture.as_ref().is_some_and(Capture::talking);
        let mut speaking = self.hearing.speaking();
        speaking.sort_unstable();
        let sharing_phase = self.state.sharing.as_ref().map(|sharing| sharing.phase);
        let filming = self.filming.is_some();
        let snapshot = Arc::clone(&self.discord_states.borrow());
        let unchanged = self.participants_key.as_ref().is_some_and(|key| {
            key.snapshot
                .upgrade()
                .is_some_and(|prev| Arc::ptr_eq(&prev, &snapshot))
                && key.channel == self.channel
                && key.muted == self.state.muted
                && key.deafened == self.state.deafened
                && key.sharing_phase == sharing_phase
                && key.filming == filming
                && key.talking == talking
                && key.speaking == speaking
        });
        if !unchanged {
            let participants = discord_participants(
                &snapshot,
                &self.channel,
                &self.me,
                self.state,
                &speaking,
                talking,
                self.filming.as_ref().map(|filming| &filming.feed),
                &self.cameras,
            );
            self.participants_key = Some(ParticipantsKey {
                snapshot: Arc::downgrade(&snapshot),
                channel: self.channel.clone(),
                muted: self.state.muted,
                deafened: self.state.deafened,
                sharing_phase,
                filming,
                talking,
                speaking,
            });
            if participants != self.state.participants {
                self.state.participants = participants;
                self.send_state();
            }
        }
        self.cameras.ask(
            &mut self.call,
            self.state
                .participants
                .iter()
                .filter(|person| !person.local)
                .count(),
        );
        if let Some(groups) = self.soundboard.groups(
            &self.discord_states.borrow(),
            &self.me,
            self.guild,
            &self.channel,
        ) {
            self.state.soundboard = groups;
            self.send_state();
        }
        self.play_join_sound();
        // The signal icon and the encryption it says change seldom; the
        // pings themselves the UI reads only while it shows them.
        let (ping, loss, end_to_end) = self.link.summary();
        let quality = Quality::of(ping, loss);
        if (quality, end_to_end) != (self.state.link_quality, self.state.end_to_end) {
            self.state.link_quality = quality;
            self.state.end_to_end = end_to_end;
            self.send_state();
        }
        self.ring_back();
    }

    /// Discord's client says why in the DM, then leaves.
    fn on_alone(&mut self) -> Flow {
        if idle(&self.discord_states.borrow(), self.guild, &self.channel) {
            tracing::info!(target: LOG, "alone in a DM call for too long; leaving it");
            self.discord.bot_message(&self.channel, IDLE_NOTE);
            return Flow::Leave;
        }
        self.by_myself = false;
        Flow::Continue
    }

    /// Discord's snapshot changed, or its service ended.
    fn on_snapshot(&mut self, changed: bool) -> Result<()> {
        if !changed || self.discord_states.borrow().status != Status::Online {
            bail!("Lost the connection to Discord. Join again when it's back.");
        }
        // A channel made for the call may be named only now.
        if let Some(name) = call_name(&self.discord_states.borrow(), self.guild, &self.channel)
            && name != self.state.name
        {
            name.clone_into(&mut self.state.name);
            self.send_state();
        }
        Ok(())
    }

    /// Stops what the call started, shows it leaving, and leaves it on the
    /// voice server and Discord; the call ends with `result`.
    async fn leave(mut self, result: Result<()>) -> Result<()> {
        // A sound sent just before leaving reaches the call first: Discord plays
        // it only for someone still there, and ExitSounds awaits its request
        // before it disconnects. Discord answers in a fraction of a second; one
        // that doesn't is left behind.
        let deadline = tokio::time::Instant::now() + SOUND_SEND_WAIT;
        for sent in self.sending_sounds.drain(..) {
            let _ = tokio::time::timeout_at(deadline, sent).await;
        }
        if let Some(stopped) = self.share.take() {
            stopped.stop(self.discord, self.state);
        }
        for stopped in self.watches.drain(..) {
            stopped.stop(self.discord, self.state);
        }
        self.state.phase = Phase::Leaving;
        self.send_state();
        self.ringback = None;
        self.capture = None;
        self.opening = None;
        if let Some(stopped) = self.filming.take() {
            stopped.stop(&mut self.call);
        }
        drop(self.cameras);
        self.hearing.set_output(None);
        self.call.leave();
        self.discord.heard_in_call(self.guild, &self.channel, &[]);
        self.discord.leave(self.guild);
        result
    }

    /// Shows the UI the call as it is now.
    pub(super) fn send_state(&self) {
        self.snapshots.send_replace(self.state.clone());
    }

    /// Tells Discord whether this account is muted, deafened or filming.
    pub(super) fn tell_discord(&self) {
        self.discord.set_self(
            self.guild,
            &self.channel,
            self.state.muted,
            self.state.deafened,
            self.state.camera_phase == CameraPhase::On,
        );
    }

    /// Whether this account is in a DM call, the only kind that rings.
    pub(super) fn in_dm(&self) -> bool {
        self.guild == PRIVATE
    }
}

/// The voice connection ended under the call.
fn on_disconnected(reason: &str) -> Result<Flow> {
    tracing::warn!(target: LOG, %reason, "Discord voice disconnected");
    bail!("Discord voice disconnected. Join again to reconnect.");
}
