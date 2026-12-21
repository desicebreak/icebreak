//! What the live tests share: logging, the voice worker and the chat actor of
//! Matrix alone, which `icebreak-core` runs beside Discord in the program.
use std::{path::PathBuf, sync::Arc, thread};

use anyhow::{Context, Result};
use icebreak_model::voice::{Phase, State, said};
use icebreak_protocol::{
    backend::{CallContext, CallRegistry, VoiceHandle, Which},
    chat::{Command, Event, Route},
};
use tokio::sync::{
    mpsc::{self, UnboundedReceiver, UnboundedSender},
    watch,
};

use crate::{
    chat::{self, Matrix, MatrixCalls, MatrixVoice},
    session::SessionLease,
};

/// Logs to standard error as `RUST_LOG` says, once per process.
pub fn logging() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

/// One voice call at a time on a native thread, as the program's worker runs
/// them, for the calls offered in `calls`.
pub struct Controller {
    voice: VoiceHandle,
    pub states: watch::Receiver<State>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Controller {
    /// The worker for the calls of the account `session` holds.
    pub fn start(session: SessionLease) -> Result<Self> {
        let calls = CallRegistry::default();
        calls.add(Arc::new(MatrixCalls(session)));
        Self::with_calls(calls)
    }

    pub fn with_calls(calls: CallRegistry) -> Result<Self> {
        let (commands, receiver) = mpsc::unbounded_channel();
        let initial = State::default();
        let (states, snapshots) = watch::channel(initial.clone());
        let worker = thread::Builder::new()
            .name("icebreak-voice".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("a runtime for the voice worker");
                runtime.block_on(
                    tokio::task::LocalSet::new()
                        .run_until(worker(calls, receiver, states, initial)),
                );
            })
            .context("could not start voice worker")?;
        Ok(Self {
            voice: VoiceHandle::new(commands, snapshots.clone()),
            states: snapshots,
            thread: Some(worker),
        })
    }

    pub fn handle(&self) -> VoiceHandle {
        self.voice.clone()
    }

    pub fn command(&self, command: icebreak_model::voice::Command) -> bool {
        self.voice.command(command)
    }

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
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

async fn worker(
    calls: CallRegistry,
    mut commands: mpsc::UnboundedReceiver<icebreak_model::voice::Command>,
    snapshots: watch::Sender<State>,
    mut state: State,
) {
    use icebreak_model::voice::Command as Voice;
    while let Some(command) = commands.recv().await {
        match command {
            Voice::Join(id) => {
                state.error = None;
                state.room = Some(id.clone());
                state.name.clear();
                state.phase = Phase::Joining;
                state.muted = true;
                state.deafened = false;
                state.unmute_on_undeafen = false;
                snapshots.send_replace(state.clone());
                let result = match calls.owner(&id) {
                    Some(provider) => {
                        let context = CallContext {
                            state: &mut state,
                            commands: &mut commands,
                            snapshots: &snapshots,
                            remembered: None,
                        };
                        provider.call(&id, context).await
                    }
                    None => Err(anyhow::anyhow!("Matrix isn't signed in.")),
                };
                if let Err(error) = result {
                    let ended = "Voice ended. Join again to reconnect.";
                    state.error = Some(said(&error.to_string(), ended, ended));
                }
                state.disconnected();
            }
            Voice::Devices => match icebreak_media::voice_devices::devices(&mut state) {
                Ok(()) => state.error = None,
                Err(error) => state.error = Some(error.to_string()),
            },
            Voice::Microphone(id) => state.microphone = Some(id),
            Voice::Speaker(id) => state.speaker = Some(id),
            Voice::LeaveStale => {
                for provider in calls.providers() {
                    provider.leave_stale().await;
                }
            }
            _ => {}
        }
        snapshots.send_replace(state.clone());
    }
}

/// The chat actor with Matrix and nothing else: it signs in or restores the
/// saved session, and carries out commands until it signs out or the
/// commands end.
pub async fn run(
    root: PathBuf,
    which: Which,
    mut commands: UnboundedReceiver<Command>,
    events: UnboundedSender<Event>,
) {
    let session = match chat::open(root, which).await {
        Ok(session) => session,
        Err(error) => {
            let _ = events.send(Event::Error(error.to_string()));
            return;
        }
    };
    let calls = CallRegistry::default();
    let mut voice = Controller::with_calls(calls.clone()).expect("a voice worker");
    let mut control = MatrixVoice::new(voice.handle(), calls, session.lease());
    let mut matrix = Matrix::connect(session, &events).await;
    loop {
        matrix.restart_sync(&events).await;
        tokio::select! {
            command = commands.recv() => match command {
                None => break,
                Some(command) => match command.route() {
                    Route::Voice => {
                        if let Command::Voice(command) = command {
                            voice.command(command);
                        }
                    }
                    _ => {
                        if !matrix.command(command, &mut control, &events).await {
                            break;
                        }
                    }
                },
            },
            changed = voice.states.changed(), if voice.states.has_changed().is_ok() => {
                if changed.is_ok() {
                    let _ = events.send(Event::Voice(voice.states.borrow_and_update().clone()));
                }
            }
            wake = matrix.wait() => matrix.handle(wake, &control, &events).await,
        }
    }
    drop(control);
    voice.stop().await;
    matrix.stop().await;
}
