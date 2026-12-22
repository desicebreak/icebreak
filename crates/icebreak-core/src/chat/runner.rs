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
    chat::{Command, Event, Route},
    runtime::{BackgroundRuntime, BackgroundTask},
};

/// The networks a program carries, in the order it registered them: the
/// window restores with the first that has an account saved.
pub type Networks = Arc<[Arc<dyn Network>]>;

static REGISTERED: OnceLock<Networks> = OnceLock::new();

/// What one of the registered networks' links names, when Icebreak can open
/// it itself; the first network that knows the link answers. Links are read
/// as Icebreak starts, before the application exists, so this asks the
/// networks and not the application's table.
pub fn link(link: &str) -> Option<icebreak_protocol::backend::Linked> {
    asked().iter().find_map(|network| network.link(link))
}

/// The URL schemes the desktop hands to Icebreak for the registered
/// networks' links, without the colon, made once and kept for the
/// program's life. Icebreak's own scheme is no network's.
pub fn link_schemes() -> &'static [&'static str] {
    static ALL: OnceLock<&'static [&'static str]> = OnceLock::new();
    ALL.get_or_init(|| {
        let all: Vec<&'static str> = asked()
            .iter()
            .flat_map(|network| network.schemes().iter().copied())
            .collect();
        Box::leak(all.into_boxed_slice())
    })
}

/// Registers the networks this program carries, once, as it starts.
pub fn register(networks: Networks) {
    let _ = REGISTERED.set(networks);
}

/// The networks the program registered; none before it does.
pub fn registered() -> Networks {
    REGISTERED.get().cloned().unwrap_or_else(|| Arc::new([]))
}

/// The networks asked what no session answers: those the program
/// registered, or in tests, which register none, the fixtures'.
pub(crate) fn asked() -> Networks {
    let registered = registered();
    #[cfg(any(test, feature = "test-fixtures"))]
    if registered.is_empty() {
        return crate::application::discord_networks();
    }
    registered
}

/// Whether Icebreak can start without the sign-in screen: a network
/// registered has an account saved active on this device.
pub fn can_restore(root: &std::path::Path) -> bool {
    registered()
        .iter()
        .any(|network| has_active(network.as_ref(), root))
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
    serve(runtime, root, networks, which, &mut commands, &events).await;
    // Refuse commands before the events end: whoever sees them end, on another
    // thread, can't have a command still taken. Left to drop, a parameter
    // declared later goes first, so the events would end first.
    commands.close();
}

/// Runs the sessions until the window drops its commands or all have ended.
async fn serve(
    runtime: Arc<BackgroundRuntime>,
    root: PathBuf,
    networks: Networks,
    which: Which,
    commands: &mut UnboundedReceiver<Command>,
    events: &UnboundedSender<Event>,
) {
    // The network the window signs in with: the one signing in, or the
    // first with an account to restore.
    let window = match &which {
        Which::SignIn(answers) => answers.network.info(),
        Which::Saved => match networks
            .iter()
            .find(|network| has_active(network.as_ref(), &root))
            .or(networks.first())
        {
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
    // The window's session alone gets it, and no copy stays here: what a
    // sign-in was given, a password among it, is wiped once that session has
    // used it.
    let mut which = Some(which);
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
        let which = signs_in_window
            .then(|| which.take())
            .flatten()
            .unwrap_or(Which::Saved);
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
    // A network signing out leaves the others running; the backend ends
    // once every session has, signed out or failed.
    {
        let all_ended = async {
            for session in &sessions {
                session.commands.closed().await;
            }
        };
        tokio::pin!(all_ended);
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    None => break,
                    Some(command) => route(command, &sessions, &voice),
                },
                changed = voice.states.changed(), if voice.states.has_changed().is_ok() => {
                    if changed.is_ok() {
                        let _ = events.send(Event::Voice(voice.states.borrow_and_update().clone()));
                    }
                }
                () = &mut all_ended => break,
            }
        }
    }
    // Each session stops as its commands end, and leaves its call first.
    for session in sessions {
        drop(session.commands);
        let _ = session.task.await;
    }
    voice.stop().await;
}

/// Hands a command to the session of the network it's for, or to each
/// network's for the commands every network follows. A command for a
/// network this build doesn't run is dropped.
fn route(command: Command, sessions: &[Running], voice: &Controller) {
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
        Route::Discord => &network::DISCORD,
        Route::Matrix => &network::MATRIX,
        Route::Fluxer => &network::FLUXER,
    };
    if let Some(session) = sessions.iter().find(|session| session.network == network) {
        let _ = session.commands.send(command);
    }
}
