//! Runs one voice call at a time on a native thread, on the account whose
//! call it is, and remembers the devices chosen.
use std::{
    path::{Path, PathBuf},
    thread,
};

use anyhow::{Context, Result};
use tokio::sync::{mpsc, watch};

use icebreak_media::voice_devices::{Chosen, ShareAudio, devices, trim_after_call};
use icebreak_model::{
    network::Network,
    voice::{Command, Phase, State, said},
};
use icebreak_protocol::backend::{CallContext, CallRegistry, VoiceHandle};

pub struct Controller {
    voice: VoiceHandle,
    pub states: watch::Receiver<State>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Controller {
    /// Starts with the devices chosen earlier on this machine, and saves each
    /// new choice to `devices`, a file that never leaves it. A call is
    /// joined with the account in `calls` whose call it is.
    pub(crate) fn start_remembering(calls: CallRegistry, devices: Option<PathBuf>) -> Result<Self> {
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
            voice: VoiceHandle::new(commands, snapshots.clone()),
            states: snapshots,
            thread: Some(worker),
        })
    }

    /// The thread, as a session drives it.
    pub fn handle(&self) -> VoiceHandle {
        self.voice.clone()
    }

    pub fn command(&self, command: Command) -> bool {
        self.voice.command(command)
    }

    /// Leaves the call and ends the thread, whoever still holds a handle.
    pub async fn stop(&mut self) {
        self.voice.close();
        if let Some(worker) = self.thread.take() {
            let _ = tokio::task::spawn_blocking(move || worker.join()).await;
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.voice.close();
        // Shutdown is bounded by the join and departure deadlines. Keep the
        // process alive long enough to leave the call and release audio devices.
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

async fn worker(
    calls: CallRegistry,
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
            // The lists say themselves that they found nothing.
            Command::Devices => {
                if let Err(error) = devices(&mut state) {
                    tracing::warn!(%error, "could not list the audio devices");
                }
            }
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
            Command::LeaveStale => {
                for provider in calls.providers() {
                    provider.leave_stale().await;
                }
            }
            _ => {}
        }
        snapshots.send_replace(state.clone());
    }
}

/// One call, from joining until leaving, with the account whose call it is.
async fn join(
    calls: &CallRegistry,
    id: String,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    let Some(provider) = calls.owner(&id) else {
        anyhow::bail!(
            "{} isn't signed in on this device.",
            Network::of(&id).info().name
        );
    };
    let context = CallContext {
        state,
        commands,
        snapshots,
        remembered,
    };
    provider.call(&id, context).await
}

#[cfg(test)]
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
        let start =
            || Controller::start_remembering(CallRegistry::default(), Some(path.clone())).unwrap();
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
