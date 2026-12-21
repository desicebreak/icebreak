//! The calls the voice thread joins: each session offers its account's as
//! a [`CallProvider`] in the [`CallRegistry`], and drives the thread
//! through a [`VoiceHandle`].

use std::{
    future::Future,
    path::Path,
    pin::Pin,
    sync::{Arc, RwLock},
};

use tokio::sync::{mpsc, watch};

use icebreak_model::voice::{Command, State};

/// A future the voice thread runs on its own, single-threaded runtime.
pub type LocalBoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// What a call runs with on the voice thread: the state it keeps up to
/// date and sends, the commands that reach it while joined, and the file
/// the devices chosen are remembered in.
pub struct CallContext<'a> {
    pub state: &'a mut State,
    pub commands: &'a mut mpsc::UnboundedReceiver<Command>,
    pub snapshots: &'a watch::Sender<State>,
    pub remembered: Option<&'a Path>,
}

/// The calls one signed-in account can join.
pub trait CallProvider: Send + Sync {
    /// Whether the room's call is this account's to join.
    fn owns(&self, room: &str) -> bool;
    /// Joins the room's call, and runs it until it's left.
    fn call<'a>(
        &'a self,
        room: &'a str,
        context: CallContext<'a>,
    ) -> LocalBoxFuture<'a, anyhow::Result<()>>;
    /// Leaves what this device left behind in calls when it last quit
    /// during one.
    fn leave_stale(&self) -> LocalBoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

/// The calls the signed-in accounts offer. A session adds its provider as
/// it connects and removes it as it stops; the voice thread looks a room's
/// up as it joins one.
#[derive(Clone)]
pub struct CallRegistry(watch::Sender<Vec<Arc<dyn CallProvider>>>);

impl Default for CallRegistry {
    fn default() -> Self {
        Self(watch::Sender::new(Vec::new()))
    }
}

impl CallRegistry {
    pub fn add(&self, provider: Arc<dyn CallProvider>) {
        self.0.send_modify(|providers| providers.push(provider));
    }

    pub fn remove(&self, provider: &Arc<dyn CallProvider>) {
        self.0.send_if_modified(|providers| {
            let before = providers.len();
            providers.retain(|offered| !same(offered, provider));
            providers.len() != before
        });
    }

    /// The provider whose account owns the room's call.
    pub fn owner(&self, room: &str) -> Option<Arc<dyn CallProvider>> {
        self.0
            .borrow()
            .iter()
            .find(|provider| provider.owns(room))
            .cloned()
    }

    /// Every provider offered now.
    pub fn providers(&self) -> Vec<Arc<dyn CallProvider>> {
        self.0.borrow().clone()
    }
}

/// Whether two providers are the same one, whatever vtable each carries.
fn same(one: &Arc<dyn CallProvider>, other: &Arc<dyn CallProvider>) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(one), Arc::as_ptr(other))
}

/// The voice thread, as a session drives it: its commands, and the state
/// it publishes. Every handle stops reaching the thread once it's
/// [closed](Self::close), so the thread ends whoever still holds one.
#[derive(Clone)]
pub struct VoiceHandle {
    commands: Arc<RwLock<Option<mpsc::UnboundedSender<Command>>>>,
    states: watch::Receiver<State>,
}

impl VoiceHandle {
    pub fn new(commands: mpsc::UnboundedSender<Command>, states: watch::Receiver<State>) -> Self {
        Self {
            commands: Arc::new(RwLock::new(Some(commands))),
            states,
        }
    }

    /// Sends a command to the thread; says whether it's still running.
    pub fn command(&self, command: Command) -> bool {
        let commands = self
            .commands
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        commands
            .as_ref()
            .is_some_and(|sender| sender.send(command).is_ok())
    }

    /// Whether a call is joined or joining.
    pub fn active(&self) -> bool {
        self.states.borrow().active()
    }

    /// The room of the call joined or joining.
    pub fn room(&self) -> Option<String> {
        self.states.borrow().room.clone()
    }

    /// The state as the thread publishes it.
    pub fn states(&self) -> watch::Receiver<State> {
        self.states.clone()
    }

    /// Waits until no call is joined or joining: what the last one held is
    /// let go by then.
    pub async fn idle(&self) {
        let mut states = self.states.clone();
        let _ = states.wait_for(|state| !state.active()).await;
    }

    /// Stops every handle reaching the thread: it leaves its call and ends.
    pub fn close(&self) {
        let mut commands = self
            .commands
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        commands.take();
    }
}
