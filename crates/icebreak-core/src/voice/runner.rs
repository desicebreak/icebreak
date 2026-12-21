//! Runs one voice call at a time on a native thread, on the network the
//! channel is from, and remembers the devices chosen.
use std::{
    path::{Path, PathBuf},
    thread,
};

use anyhow::{Context, Result};
#[cfg(feature = "discord")]
use icebreak_discord_api::service::Discord;
#[cfg(feature = "matrix")]
use icebreak_matrix::session::SessionLease;

use tokio::sync::{mpsc, watch};

use icebreak_media::voice_devices::{Chosen, ShareAudio, devices, trim_after_call};
use icebreak_model::voice::{Command, Phase, State, said};

/// The networks whose voice channels can be joined, one call at a time.
pub(crate) struct Calls {
    /// The session lease holds the SDK store lock until native departure finishes.
    #[cfg(feature = "matrix")]
    pub session: SessionLease,
    /// The linked Discord account, which linking or unlinking changes while
    /// Icebreak runs.
    #[cfg(feature = "discord")]
    pub discord: watch::Receiver<Option<Discord>>,
}

pub struct Controller {
    commands: Option<mpsc::UnboundedSender<Command>>,
    pub states: watch::Receiver<State>,
    thread: Option<thread::JoinHandle<()>>,
    // What `restart` starts again with.
    #[cfg(feature = "matrix")]
    devices: Option<PathBuf>,
    #[cfg(all(feature = "matrix", feature = "discord"))]
    discord: watch::Receiver<Option<Discord>>,
}

impl Controller {
    /// Starts with the devices chosen earlier on this machine, and saves each
    /// new choice to `devices`, a file that never leaves it.
    pub(crate) fn start_remembering(calls: Calls, devices: Option<PathBuf>) -> Result<Self> {
        #[cfg(all(feature = "matrix", feature = "discord"))]
        let discord = calls.discord.clone();
        #[cfg(feature = "matrix")]
        let remembered = devices.clone();
        let (commands, receiver) = mpsc::unbounded_channel();
        let mut initial = State::default();
        if let Some(path) = &devices {
            let chosen = Chosen::read(path);
            initial.microphone = chosen.microphone;
            initial.speaker = chosen.speaker;
            initial.camera = chosen.camera;
            initial.quality = chosen.quality;
            (initial.stream_audio, initial.stream_app) = chosen.audio.restored();
        }
        let (states, snapshots) = watch::channel(initial.clone());
        let worker = thread::Builder::new()
            .name("icebreak-voice".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => runtime.block_on(
                        tokio::task::LocalSet::new()
                            .run_until(worker(calls, receiver, states, initial, devices)),
                    ),
                    Err(_) => {
                        states.send_modify(|state| {
                            state.error = Some(
                                "Could not start voice. Restart Icebreak and try again.".into(),
                            );
                        });
                    }
                }
            })
            .context("could not start voice worker")?;
        Ok(Self {
            commands: Some(commands),
            states: snapshots,
            thread: Some(worker),
            #[cfg(feature = "matrix")]
            devices: remembered,
            #[cfg(all(feature = "matrix", feature = "discord"))]
            discord,
        })
    }

    /// Starts the worker again after `stop`, as after a failed sign-out.
    #[cfg(feature = "matrix")]
    pub(crate) fn restart(&mut self, session: SessionLease) {
        let calls = Calls {
            session,
            #[cfg(feature = "discord")]
            discord: self.discord.clone(),
        };
        if let Ok(controller) = Self::start_remembering(calls, self.devices.clone()) {
            *self = controller;
        }
    }

    pub fn command(&self, command: Command) -> bool {
        self.commands
            .as_ref()
            .is_some_and(|sender| sender.send(command).is_ok())
    }

    pub async fn stop(&mut self) {
        self.commands.take();
        if let Some(worker) = self.thread.take() {
            let _ = tokio::task::spawn_blocking(move || worker.join()).await;
        }
    }
}

#[cfg(feature = "matrix")]
impl icebreak_matrix::chat::VoiceControl for Controller {
    fn command(&self, command: Command) -> bool {
        Self::command(self, command)
    }

    fn active(&self) -> bool {
        self.states.borrow().active()
    }

    async fn stop(&mut self) {
        Self::stop(self).await;
    }

    fn restart(&mut self, session: SessionLease) {
        Self::restart(self, session);
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.commands.take();
        // Shutdown is bounded by the join and departure deadlines. Keep the
        // process alive long enough to leave Matrix and release audio devices.
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

async fn worker(
    calls: Calls,
    mut commands: mpsc::UnboundedReceiver<Command>,
    snapshots: watch::Sender<State>,
    mut state: State,
    remembered: Option<PathBuf>,
) {
    while let Some(command) = commands.recv().await {
        match command {
            Command::Join(id) => {
                state.error = None;
                state.room = Some(id.clone());
                state.name.clear();
                state.phase = Phase::Joining;
                state.muted = true;
                state.deafened = false;
                state.unmute_on_undeafen = false;
                snapshots.send_replace(state.clone());
                let result = join(
                    &calls,
                    id,
                    &mut state,
                    &mut commands,
                    &snapshots,
                    remembered.as_deref(),
                )
                .await;
                if let Err(error) = result {
                    let ended = "Voice ended. Join again to reconnect.";
                    state.error = Some(said(&error.to_string(), ended, ended));
                }
                state.disconnected();
                trim_after_call();
            }
            Command::Devices => match devices(&mut state) {
                Ok(()) => state.error = None,
                Err(error) => state.error = Some(error.to_string()),
            },
            Command::Microphone(id) => {
                state.microphone = Some(id);
                Chosen::write(remembered.as_deref(), &state);
            }
            Command::Speaker(id) => {
                state.speaker = Some(id);
                Chosen::write(remembered.as_deref(), &state);
            }
            Command::StreamAudio(audio) => {
                state.share_audio(audio);
                Chosen::write(remembered.as_deref(), &state);
            }
            Command::Camera(id) => {
                state.camera = Some(id);
                Chosen::write(remembered.as_deref(), &state);
            }
            #[cfg(feature = "matrix")]
            Command::LeaveStale => icebreak_matrix::voice::leave_stale(&calls.session).await,
            _ => {}
        }
        snapshots.send_replace(state.clone());
    }
}

/// One call, from joining until leaving, on the network the channel is from.
#[allow(
    unused_variables,
    reason = "a build without one of the networks leaves some unused"
)]
async fn join(
    calls: &Calls,
    id: String,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    #[cfg(feature = "discord")]
    if icebreak_model::network::Network::of(&id) == icebreak_model::network::Network::Discord {
        let discord = calls.discord.borrow().clone();
        return match (discord, icebreak_discord_text::discord::parse_room(&id)) {
            (Some(discord), Some((guild, channel))) => {
                icebreak_discord_voice::discord_voice::call(
                    &discord, guild, channel, state, commands, snapshots, remembered,
                )
                .await
            }
            _ => Err(anyhow::anyhow!("Discord isn't linked on this device.")),
        };
    }
    #[cfg(feature = "matrix")]
    return icebreak_matrix::voice::call(
        &calls.session,
        id,
        state,
        commands,
        snapshots,
        remembered,
    )
    .await;
    #[cfg(not(feature = "matrix"))]
    Err(anyhow::anyhow!(
        "This build of Icebreak has no Matrix voice."
    ))
}

#[cfg(all(test, feature = "discord", not(feature = "matrix")))]
mod tests {
    use super::*;
    use icebreak_media::voice_devices::DEVICES;
    use icebreak_model::voice::StreamAudio;

    /// The worker saves the stream's audio as it's chosen, in a call or
    /// not, and the next start shares the same.
    #[test]
    fn the_streams_audio_chosen_is_there_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(DEVICES);
        let start = || {
            let calls = Calls {
                discord: watch::channel(None).1,
            };
            Controller::start_remembering(calls, Some(path.clone())).unwrap()
        };
        // Dropped, the worker ends once it has done what it was told.
        let stop = |voice: Controller| drop(voice);
        let voice = start();
        assert_eq!(voice.states.borrow().stream_audio, StreamAudio::All);
        assert!(voice.command(Command::StreamAudio(StreamAudio::Off)));
        stop(voice);
        let voice = start();
        assert_eq!(voice.states.borrow().stream_audio, StreamAudio::Off);
        assert!(voice.command(Command::StreamAudio(StreamAudio::All)));
        stop(voice);
        let voice = start();
        assert_eq!(voice.states.borrow().stream_audio, StreamAudio::All);
        stop(voice);
    }
}
