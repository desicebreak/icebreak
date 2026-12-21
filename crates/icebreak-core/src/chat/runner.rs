//! The router: starts a session for each network and the voice thread,
//! hands each command to the session of the network it's for, and passes
//! the voice thread's state on. Each session sends its own events.

use std::{
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::voice::Controller;
use icebreak_media::voice_devices::DEVICES;
use icebreak_model::network::{self, NetworkInfo};
use icebreak_protocol::{
    backend::{CallRegistry, Network, SessionContext, Which},
    chat::{AccountCommand, Command, Event, Route},
    runtime::{BackgroundRuntime, BackgroundTask},
};

/// The networks a program carries, in the order it registered them: the
/// first is the one the window signs in with when it restores.
pub type Networks = Arc<[Arc<dyn Network>]>;

static REGISTERED: OnceLock<Networks> = OnceLock::new();

/// Registers the networks this program carries, once, as it starts.
pub fn register(networks: Networks) {
    let _ = REGISTERED.set(networks);
}

/// The networks the program registered; none before it does.
pub fn registered() -> Networks {
    REGISTERED.get().cloned().unwrap_or_else(|| Arc::new([]))
}

/// Whether Icebreak can start without the sign-in screen: the first
/// network registered, which the window signs in with, has an account
/// saved active on this device.
pub fn can_restore(root: &std::path::Path) -> bool {
    registered()
        .first()
        .is_some_and(|network| has_active(network.as_ref(), root))
}

/// Whether `network` is registered and has an account saved active here.
pub fn has_saved(network: network::Network, root: &std::path::Path) -> bool {
    registered()
        .iter()
        .any(|carried| carried.info() == network.info() && has_active(carried.as_ref(), root))
}

fn has_active(network: &dyn Network, root: &std::path::Path) -> bool {
    network.saved(root).iter().any(|account| account.active)
}

/// A network's running session.
struct Running {
    network: &'static NetworkInfo,
    commands: UnboundedSender<Command>,
    task: BackgroundTask<()>,
}

pub async fn run(
    runtime: Arc<BackgroundRuntime>,
    root: PathBuf,
    networks: Networks,
    which: Which,
    mut commands: UnboundedReceiver<Command>,
    events: UnboundedSender<Event>,
) {
    // The network the window signs in with: the one signing in, or the
    // first to restore.
    let window = match &which {
        Which::SignIn(answers) => answers.network.info(),
        Which::Saved => match networks.first() {
            Some(network) => network.info(),
            None => {
                let _ = events.send(Event::Error(
                    "This build of Icebreak has no networks.".into(),
                ));
                return;
            }
        },
    };
    if !networks.iter().any(|network| network.info() == window) {
        let _ = events.send(Event::Error(format!(
            "This build of Icebreak has no {} sign-in.",
            window.name
        )));
        return;
    }
    let calls = CallRegistry::default();
    let Ok(mut voice) = Controller::start_remembering(calls.clone(), Some(root.join(DEVICES)))
    else {
        let _ = events.send(Event::Error(
            "Could not start the voice worker. Restart Icebreak and retry.".into(),
        ));
        return;
    };
    let mut sessions = Vec::with_capacity(networks.len());
    for network in networks.iter() {
        let signs_in_window = network.info() == window;
        let context = SessionContext {
            root: root.clone(),
            events: events.clone(),
            voice: voice.handle(),
            calls: calls.clone(),
            runtime: runtime.clone(),
            signs_in_window,
        };
        let which = if signs_in_window {
            which.clone()
        } else {
            Which::Saved
        };
        match network.start(context, which) {
            Ok(session) => sessions.push(Running {
                network: network.info(),
                commands: session.commands,
                task: session.task,
            }),
            Err(error) => {
                let _ = events.send(Event::Error(format!(
                    "{} couldn't start: {error}",
                    network.info().name
                )));
                if signs_in_window {
                    voice.stop().await;
                    return;
                }
            }
        }
    }
    // The window's account ending, signed out or failed, ends the rest.
    let window_session = sessions
        .iter()
        .find(|session| session.network == window)
        .map(|session| session.commands.clone());
    loop {
        let window_ended = async {
            match &window_session {
                Some(commands) => commands.closed().await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            command = commands.recv() => match command {
                None => break,
                Some(command) => route(command, &sessions, window, &voice),
            },
            changed = voice.states.changed(), if voice.states.has_changed().is_ok() => {
                if changed.is_ok() {
                    let _ = events.send(Event::Voice(voice.states.borrow_and_update().clone()));
                }
            }
            () = window_ended => break,
        }
    }
    // Each session stops as its commands end, and leaves its call first.
    drop(window_session);
    for session in sessions {
        drop(session.commands);
        let _ = session.task.await;
    }
    voice.stop().await;
}

/// Hands a command to the session of the network it's for: each network's
/// for the commands every network follows, and the window's for signing
/// out. A command for a network this build doesn't run is dropped.
fn route(command: Command, sessions: &[Running], window: &'static NetworkInfo, voice: &Controller) {
    let network = match command.route() {
        Route::Voice => {
            if let Command::Voice(command) = command {
                voice.command(command);
            }
            return;
        }
        Route::Every => {
            for session in sessions {
                let _ = session.commands.send(command.clone());
            }
            return;
        }
        _ if matches!(command, Command::Account(AccountCommand::Logout)) => window,
        Route::Discord => &network::DISCORD,
        Route::Matrix => &network::MATRIX,
    };
    if let Some(session) = sessions.iter().find(|session| session.network == network) {
        let _ = session.commands.send(command);
    }
}
