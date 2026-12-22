//! Joining a call: asking Discord's gateway to join until it names a voice
//! server, connecting to that, then readying the call's session.

use std::{future::Future, path::Path, pin::Pin, sync::Arc, time::Duration};

use anyhow::{Result, bail};
use icebreak_discord_api::service::{Discord, Live, Snapshot, VoiceServer};
use icebreak_discord_proto::ready::PRIVATE;
use icebreak_discord_voice_net::voice::{Call as DiscordCall, live_microphone};
use tokio::sync::{broadcast, mpsc, watch};

use super::{LOG, call_name, kind, moved_to, session::CallSession, sounds};
use crate::discord_video::decodes;
use crate::{
    discord_audio::{self, Hearing},
    discord_video::Watching as Cameras,
    soundboard::Soundboard,
};
use icebreak_media::voice_devices::devices;
use icebreak_model::voice::{Command, State};

/// Joining the call: Discord's voice server, then connecting to it.
type Joining<'a> =
    Pin<Box<dyn Future<Output = Result<(VoiceServer, DiscordCall), (Step, anyhow::Error)>> + 'a>>;

/// Where joining a call failed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    /// Asking Discord's gateway to join, until it names a voice server.
    Asking,
    /// Connecting to that voice server.
    Connecting,
}

/// Logs why joining failed, and gives the error the call ends with, which
/// the UI shows: the gateway's own sentence, or the voice server's step.
pub(super) fn join_failed(guild: &str, step: Step, error: anyhow::Error) -> anyhow::Error {
    tracing::warn!(
        target: LOG,
        error = format!("{error:#}"),
        kind = kind(guild),
        ?step,
        "could not join the Discord call"
    );
    match step {
        Step::Asking => error,
        Step::Connecting => {
            let shown = format!("Couldn't connect to Discord voice: {error}.");
            error.context(shown)
        }
    }
}

/// Connects to the voice server Discord assigned for `channel`.
fn connect<'a>(
    server: VoiceServer,
    guild: &'a str,
    channel: String,
    hearing: Arc<Hearing>,
) -> Joining<'a> {
    Box::pin(async move {
        // Discord sends each camera in a codec this computer decodes.
        let decodes = decodes().await;
        match DiscordCall::connect_decoding(&server, guild, &channel, hearing, decodes).await {
            Ok(call) => Ok((server, call)),
            Err(error) => Err((Step::Connecting, error)),
        }
    })
}

impl<'a> CallSession<'a> {
    /// Asks Discord to join `channel` and connects to its voice server, then
    /// readies the call: `None` once it ended before connecting, as a leave
    /// or a join on another client ends it.
    pub(super) async fn join(
        discord: &'a Discord,
        guild: &'a str,
        channel: &str,
        state: &'a mut State,
        commands: &'a mut mpsc::UnboundedReceiver<Command>,
        snapshots: &'a watch::Sender<State>,
        remembered: Option<&'a Path>,
    ) -> Result<Option<Self>> {
        let discord_states = discord.snapshots();
        let me = discord_states.borrow().user_id.clone().unwrap_or_default();
        call_name(&discord_states.borrow(), guild, channel)
            .unwrap_or(if guild == PRIVATE {
                "Discord call"
            } else {
                "Discord voice"
            })
            .clone_into(&mut state.name);
        snapshots.send_replace(state.clone());

        let (ended, endings) = mpsc::unbounded_channel();
        let hearing = Arc::new(Hearing::new(ended));
        // From before joining, so that a move while connecting is heard.
        let mut live = discord.live();
        let joined = connecting(
            discord,
            guild,
            channel,
            state,
            commands,
            snapshots,
            &discord_states,
            &hearing,
            &mut live,
        )
        .await?;
        let Some((server, mut call, channel)) = joined else {
            return Ok(None);
        };
        // The call goes on at full speed with Icebreak's window minimized or
        // hidden, behind a game or a shared screen.
        let full_speed = icebreak_audio::audio_io::FullSpeed::hold();
        let (played, reverse) = std::sync::mpsc::sync_channel(8);
        let reverse = std::sync::Arc::new(std::sync::Mutex::new(reverse));
        let (microphone, input) = live_microphone();
        let track = call.play(input);
        let _ = track.pause();
        let microphone_thread = discord_audio::MicrophoneThread::default();
        let cameras = Cameras::start(call.video_frames());
        let soundboard = Soundboard::start(discord, guild);
        let (sound_events, sounds) = sounds::ask_for_sounds(discord);
        let join_sound = sounds::join_sound_due(&discord_states.borrow(), guild, &channel);
        let link = call.stats();
        // Who the voice server says is connected goes to the gateway's
        // snapshots, which list there anyone its voice states miss.
        let connected = call.connected();
        let mut ticks = tokio::time::interval(Duration::from_millis(150));
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        Ok(Some(Self {
            discord,
            guild,
            state,
            commands,
            snapshots,
            remembered,
            speakers: None,
            link,
            connected,
            heard: 0,
            ticks,
            volumes: icebreak_audio::volume::changes(),
            by_myself: false,
            alone_until: Box::pin(tokio::time::sleep(super::IDLE_DISCONNECT)),
            join_sound,
            sounds,
            sound_events,
            sending_sounds: Vec::new(),
            soundboard,
            receiving: Arc::default(),
            sending: Arc::default(),
            unrung: false,
            ringback: None,
            ringing: None,
            watches: Vec::new(),
            starting: None,
            share: None,
            cameras,
            opening: None,
            filming: None,
            microphone_thread,
            capture: None,
            track,
            microphone,
            reverse,
            played,
            _full_speed: full_speed,
            server,
            call,
            channel,
            live,
            hearing,
            endings,
            me,
            discord_states,
        }))
    }
}

/// Joins `channel` and connects, answering commands meanwhile: the voice
/// server and its connection, with the channel the call is in by then, or
/// `None` once the call ended before connecting.
#[allow(
    clippy::too_many_arguments,
    reason = "what the call borrows, before there's a session to hold it"
)]
async fn connecting(
    discord: &Discord,
    guild: &str,
    channel: &str,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    discord_states: &watch::Receiver<Arc<Snapshot>>,
    hearing: &Arc<Hearing>,
    live: &mut broadcast::Receiver<Live>,
) -> Result<Option<(VoiceServer, DiscordCall, String)>> {
    let mut joining: Joining<'_> = Box::pin(async {
        // What this computer decodes is asked at once: the first call waits
        // for the GPU to say.
        let (server, _) = tokio::join!(discord.join(guild, channel), decodes());
        let server = server.map_err(|error| (Step::Asking, error))?;
        connect(server, guild, channel.to_owned(), hearing.clone()).await
    });
    // Where this account is, which someone such as a bot may move it from.
    let mut channel = channel.to_owned();
    let deadline = tokio::time::sleep(Duration::from_secs(35));
    tokio::pin!(deadline);
    let joined = loop {
        tokio::select! {
            biased;
            command = commands.recv() => match command {
                None | Some(Command::Leave) => {
                    discord.leave(guild);
                    return Ok(None);
                }
                // Used once the call connects.
                Some(Command::Microphone(id)) => state.microphone = Some(id),
                Some(Command::Speaker(id)) => state.speaker = Some(id),
                Some(Command::Camera(id)) => state.camera = Some(id),
                Some(Command::Devices) => { let _ = devices(state); }
                _ => {}
            },
            () = &mut deadline => {
                tracing::warn!(target: LOG, kind = kind(guild), "Discord voice took too long to connect");
                discord.leave(guild);
                bail!("Discord voice took too long to connect. Try again.");
            }
            result = &mut joining => break result,
            Ok(event) = live.recv() => match event {
                // Joined on another client meanwhile, which has the call now.
                Live::VoiceElsewhere { .. } => {
                    tracing::info!(target: LOG, "joined voice on another client while the call connected");
                    return Ok(None);
                }
                Live::VoiceChannel { guild: moved, channel: to } if moved == guild && to != channel => {
                    channel = to;
                    moved_to(state, &discord_states.borrow(), guild, &channel);
                    snapshots.send_replace(state.clone());
                }
                // Someone moved this account while it connected, as a bot
                // does from a channel that makes rooms. The connection under
                // way would end in Discord's "session is no longer valid".
                Live::VoiceMoved { guild: moved, server } if moved == guild => {
                    tracing::info!(target: LOG, "Discord moved the call while it connected");
                    joining = connect(server, guild, channel.clone(), hearing.clone());
                }
                _ => {}
            },
        }
    };
    match joined {
        Ok((server, call)) => Ok(Some((server, call, channel))),
        Err((step, error)) => {
            discord.leave(guild);
            Err(join_failed(guild, step, error))
        }
    }
}
