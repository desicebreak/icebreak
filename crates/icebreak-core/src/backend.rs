//! The networks' sessions and voice, owned for the window by one task.

use crate::chat::{Networks, run};
use std::{path::PathBuf, sync::Arc};

use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use icebreak_protocol::{
    backend::Which,
    chat::{Command, Event},
    runtime::{BackgroundRuntime, BackgroundTask},
};

/// Keep this handle for the signed-in client's lifetime, independently of the
/// selected conversation. Drop it on the client thread to cancel network work.
/// Explicit logout is a command, so the session is revoked only after voice and
/// sync have stopped successfully.
pub struct Backend {
    commands: UnboundedSender<Command>,
    _actor: BackgroundTask<()>,
    // The actor must be cancelled before its runtime is released.
    _runtime: Arc<BackgroundRuntime>,
}

impl Backend {
    /// Starts a session for each of `networks`, the window's with `which`
    /// account; see [`crate::chat::run`].
    pub fn start(
        runtime: Arc<BackgroundRuntime>,
        root: PathBuf,
        networks: Networks,
        which: Which,
    ) -> (Self, UnboundedReceiver<Event>) {
        let (commands, receiver) = mpsc::unbounded_channel();
        let (sender, events) = mpsc::unbounded_channel();
        let actor = runtime.spawn(run(
            runtime.clone(),
            root,
            networks,
            which,
            receiver,
            sender,
        ));
        (
            Self {
                commands,
                _actor: actor,
                _runtime: runtime,
            },
            events,
        )
    }

    /// Sends commands from any thread, for what has to act on a call while
    /// the window doesn't run; a command after the backend went goes nowhere.
    pub fn commands(&self) -> UnboundedSender<Command> {
        self.commands.clone()
    }

    /// Return the command on failure so the application can clear pending state.
    pub fn send(&self, command: Command) -> Result<(), Command> {
        self.commands.send(command).map_err(|error| error.0)
    }
}

#[cfg(test)]
mod tests;
