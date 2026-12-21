//! What the live tests share: logging, the voice worker and the chat actor of
//! Matrix alone, which `icebreak-core` runs beside Discord in the program.
use std::{path::PathBuf, thread};

use anyhow::{Context, Result};
use icebreak_model::voice::{Phase, State, said};
use icebreak_protocol::{
    backend::Which,
    chat::{Command, Event, Route},
};
use tokio::sync::{
    mpsc::{self, UnboundedReceiver, UnboundedSender},
    watch,
};

use crate::{
    chat::{self, Matrix, VoiceControl},
    session::SessionLease,
    voice,
};

/// Logs to standard error as `RUST_LOG` says, once per process.
pub fn logging() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}

/// One voice call at a time on a native thread, as the program's worker runs
/// them, for Matrix's calls alone.
pub struct Controller {
    commands: Option<mpsc::UnboundedSender<icebreak_model::voice::Command>>,
    pub states: watch::Receiver<State>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Controller {
    pub fn start(session: SessionLease) -> Result<Self> {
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
                        .run_until(worker(session, receiver, states, initial)),
                );
            })
            .context("could not start voice worker")?;
        Ok(Self {
            commands: Some(commands),
            states: snapshots,
            thread: Some(worker),
        })
    }

    pub fn command(&self, command: icebreak_model::voice::Command) -> bool {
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

impl Drop for Controller {
    fn drop(&mut self) {
        self.commands.take();
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

impl VoiceControl for Controller {
    fn command(&self, command: icebreak_model::voice::Command) -> bool {
        Self::command(self, command)
    }

    fn active(&self) -> bool {
        self.states.borrow().active()
    }

    async fn stop(&mut self) {
        Self::stop(self).await;
    }

    fn restart(&mut self, session: SessionLease) {
        if let Ok(controller) = Self::start(session) {
            *self = controller;
        }
    }
}

async fn worker(
    session: SessionLease,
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
                let result =
                    voice::call(&session, id, &mut state, &mut commands, &snapshots, None).await;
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
            Voice::LeaveStale => voice::leave_stale(&session).await,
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
    let mut voice = Controller::start(session.lease()).expect("a voice worker");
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
                        if !matrix.command(command, &mut voice, &events).await {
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
            wake = matrix.wait() => matrix.handle(wake, &voice, &events).await,
        }
    }
    voice.stop().await;
    matrix.stop().await;
}
