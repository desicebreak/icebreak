//! Matrix as one of the networks a program registers, and its session's
//! task: it signs in or restores the saved session, then waits on sync,
//! the room list and the open room, and on the commands the router hands
//! it, until it signs out or its commands end.

use std::path::{Path, PathBuf};

use icebreak_model::network::NetworkInfo;
use icebreak_protocol::{
    backend::{
        CallOffer, CallRegistry, FieldKind, Network, SavedAccount, Session, SessionContext,
        SignInField, SignInFlow, SignInProgress, SignInStep, VoiceHandle, Which,
    },
    chat::{AccountEvent, Command, Event},
};
use icebreak_text::i18n::later;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use super::{Matrix, MatrixCalls, open};

/// Matrix, with one account saved on this device.
pub struct MatrixNetwork;

/// Matrix's sign-in: the homeserver, Matrix ID and password, which
/// [`open`] reads.
static SIGN_IN: SignInFlow = SignInFlow {
    intro: later("Use your existing Matrix account."),
    warning: None,
    kept: None,
    beside: false,
    steps: &[SignInStep::Form {
        fields: &[
            SignInField {
                key: "homeserver",
                label: later("Homeserver"),
                kind: FieldKind::Url,
                placeholder: "",
                initial: "https://matrix.org",
            },
            SignInField {
                key: "username",
                label: later("Matrix ID"),
                kind: FieldKind::Login,
                placeholder: later("@you:matrix.org"),
                initial: "",
            },
            SignInField {
                key: "password",
                label: later("Password"),
                kind: FieldKind::Password,
                placeholder: "",
                initial: "",
            },
        ],
        submit: later("Sign in"),
        note: Some(later(
            "Sign in with your Matrix password. Single sign-on isn't available yet.",
        )),
        link: None,
    }],
};

impl Network for MatrixNetwork {
    fn info(&self) -> &'static NetworkInfo {
        &icebreak_model::network::MATRIX
    }

    /// The saved session, if there is one. Its id is behind the session's
    /// lock, which only a running session takes.
    fn saved(&self, root: &Path) -> Vec<SavedAccount> {
        if !root.join("active.toml").exists() {
            return Vec::new();
        }
        vec![SavedAccount {
            id: String::new(),
            name: String::new(),
            active: true,
        }]
    }

    fn sign_in(&self) -> &'static SignInFlow {
        &SIGN_IN
    }

    fn start(&self, context: SessionContext, which: Which) -> anyhow::Result<Session> {
        let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
        let SessionContext {
            root,
            events,
            voice,
            calls,
            runtime,
            signs_in_window,
        } = context;
        let own = OwnRuntime(Some(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("icebreak-matrix")
                .enable_all()
                .build()?,
        ));
        let session = own.handle().spawn(run(
            root,
            events,
            voice,
            calls,
            signs_in_window,
            which,
            receiver,
        ));
        let task = runtime.spawn(async move {
            let _ = session.await;
            drop(own);
        });
        Ok(Session { commands, task })
    }

    fn check_build(&self) {
        crate::check_build();
    }
}

/// The runtime a Matrix session runs on, shut down as the session ends.
///
/// Once sliding sync has run, the SDK's background tasks keep the client
/// alive after every handle to it is gone, with its stores, its session
/// lock and the event sender its notification handler holds; only the
/// runtime they run on going ends them. A session on the shared runtime
/// would leave all of that behind at each sign-out.
struct OwnRuntime(Option<tokio::runtime::Runtime>);

impl OwnRuntime {
    fn handle(&self) -> &tokio::runtime::Handle {
        self.0
            .as_ref()
            .expect("the runtime runs until dropped")
            .handle()
    }
}

impl Drop for OwnRuntime {
    fn drop(&mut self) {
        // Dropped on the shared runtime's thread, where waiting isn't
        // allowed: its tasks are dropped without waiting.
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

/// Runs the session, as [`SessionContext`] says; see the module's
/// documentation.
pub(crate) async fn run(
    root: PathBuf,
    events: UnboundedSender<Event>,
    voice: VoiceHandle,
    calls: CallRegistry,
    signs_in_window: bool,
    which: Which,
    mut commands: UnboundedReceiver<Command>,
) {
    let signing_in = matches!(which, Which::SignIn(_));
    let saved = root.join("active.toml").exists();
    let session = match open(root, which).await {
        // Signed in, the screen's sign-in is over.
        Ok(session) if signing_in => {
            let _ = events.send(Event::Account(
                icebreak_model::network::Network::Matrix,
                AccountEvent::SignIn(SignInProgress::Done),
            ));
            session
        }
        Ok(session) => session,
        // Beside the window's network, Matrix without a session of its
        // own has nothing to say: the window doesn't show it. A session
        // saved here that won't open says why, whatever the window signs in
        // with.
        Err(error) if !signs_in_window && !saved => {
            tracing::debug!(error = format!("{error:#}"), "Matrix isn't signed in");
            return;
        }
        Err(error) => {
            let _ = events.send(Event::Error(error.to_string()));
            return;
        }
    };
    let mut calls = CallOffer::new(voice, calls);
    calls.offer(std::sync::Arc::new(MatrixCalls(session.lease())));
    let mut matrix = Matrix::connect(session, &events).await;
    let mut link = icebreak_model::link::watch();
    loop {
        matrix.restart_sync(&events).await;
        tokio::select! {
            command = commands.recv() => match command {
                None => break,
                Some(command) => {
                    if !matrix.command(command, &mut calls, &events).await {
                        break;
                    }
                }
            },
            wake = matrix.wait() => matrix.handle(wake, &calls, &events).await,
            online = link.changed() => if online { matrix.network_changed().await },
        }
    }
    // Its call ends before sync does, as the store it holds goes with it.
    calls.withdraw().await;
    matrix.stop().await;
}
