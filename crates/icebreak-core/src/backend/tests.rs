//! The router with stand-in networks: where each command goes, and how
//! the backend ends only once every network's session has.

use std::{path::Path, time::Duration};

use super::*;
use icebreak_model::network::{self, DISCORD, MATRIX, NetworkInfo};
use icebreak_protocol::{
    backend::{Network, SavedAccount, Session, SessionContext, SignInFlow},
    chat::{AccountCommand, RoomCommand},
};

/// A network whose session hands each command it's given to the test, and
/// ends once told to sign out. It can't restore an account when `fails`
/// says so: it says why and ends.
struct StandIn {
    info: &'static NetworkInfo,
    fails: bool,
    given: UnboundedSender<(&'static str, Command)>,
}

impl Network for StandIn {
    fn info(&self) -> &'static NetworkInfo {
        self.info
    }

    fn saved(&self, _: &Path) -> Vec<SavedAccount> {
        Vec::new()
    }

    fn sign_in(&self) -> &'static SignInFlow {
        static FLOW: SignInFlow = SignInFlow {
            intro: "",
            warning: None,
            kept: None,
            steps: &[],
            beside: false,
        };
        &FLOW
    }

    fn start(&self, context: SessionContext, _: Which) -> anyhow::Result<Session> {
        let (commands, mut receiver) = mpsc::unbounded_channel();
        let (id, fails, given) = (self.info.id, self.fails, self.given.clone());
        let task = context.runtime.spawn(async move {
            if fails {
                let _ = context.events.send(Event::Error("no saved session".into()));
                return;
            }
            while let Some(command) = receiver.recv().await {
                let signed_out = matches!(command, Command::Account(AccountCommand::Logout(_)));
                let _ = given.send((id, command));
                if signed_out {
                    break;
                }
            }
        });
        Ok(Session { commands, task })
    }
}

/// Matrix and Discord, the window's network first; the window's fails to
/// restore when `fails` says so.
fn networks(
    window: &'static NetworkInfo,
    fails: bool,
) -> (Networks, UnboundedReceiver<(&'static str, Command)>) {
    let (given, taken) = mpsc::unbounded_channel();
    let other = if window == &MATRIX { &DISCORD } else { &MATRIX };
    let stand_in = |info, fails| -> Arc<dyn Network> {
        Arc::new(StandIn {
            info,
            fails,
            given: given.clone(),
        })
    };
    let networks: Networks = Arc::new([stand_in(window, fails), stand_in(other, false)]);
    (networks, taken)
}

async fn next<T>(receiver: &mut UnboundedReceiver<T>) -> Option<T> {
    tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("an answer in time")
}

#[test]
fn a_failed_restore_leaves_the_other_network_running_until_it_signs_out() {
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let directory = tempfile::tempdir().unwrap();
    let (networks, mut taken) = networks(&MATRIX, true);
    let (backend, mut events) = Backend::start(
        runtime.clone(),
        directory.path().into(),
        networks,
        Which::Saved,
    );
    let logout = |network| Command::Account(AccountCommand::Logout(network));
    runtime.block_on(async {
        assert!(matches!(next(&mut events).await, Some(Event::Error(_))));
        // Discord's session runs on without Matrix's.
        assert!(backend.send(logout(network::Network::Discord)).is_ok());
        assert_eq!(next(&mut taken).await.unwrap().0, "discord");
        // With no session left, the backend ends.
        assert!(next(&mut events).await.is_none());
    });
    assert!(matches!(
        backend.send(logout(network::Network::Discord)),
        Err(Command::Account(AccountCommand::Logout(_)))
    ));
}

#[test]
fn each_command_reaches_its_networks_session() {
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let directory = tempfile::tempdir().unwrap();
    // Discord signs the window in, so signing out goes to it, not Matrix.
    let (networks, mut taken) = networks(&DISCORD, false);
    let (backend, _events) = Backend::start(
        runtime.clone(),
        directory.path().into(),
        networks,
        Which::Saved,
    );
    let send = |command| assert!(backend.send(command).is_ok());
    runtime.block_on(async {
        send(Command::Room(RoomCommand::CloseRoom));
        let mut every =
            [next(&mut taken).await, next(&mut taken).await].map(|given| given.unwrap().0);
        every.sort();
        assert_eq!(every, ["discord", "matrix"]);
        send(Command::Account(AccountCommand::Unlink));
        assert_eq!(next(&mut taken).await.unwrap().0, "discord");
        // Whichever is offline tries again.
        send(Command::Account(AccountCommand::RetrySync));
        let mut every =
            [next(&mut taken).await, next(&mut taken).await].map(|given| given.unwrap().0);
        every.sort();
        assert_eq!(every, ["discord", "matrix"]);
        // Signing out goes to the network it names, the window's or not,
        // and the other runs on.
        send(Command::Account(AccountCommand::Logout(
            network::Network::Matrix,
        )));
        assert_eq!(next(&mut taken).await.unwrap().0, "matrix");
        send(Command::Account(AccountCommand::Unlink));
        assert_eq!(next(&mut taken).await.unwrap().0, "discord");
    });
}

#[test]
fn a_sign_in_to_a_network_the_build_lacks_is_refused() {
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let directory = tempfile::tempdir().unwrap();
    let (given, _taken) = mpsc::unbounded_channel();
    let networks: Networks = Arc::new([Arc::new(StandIn {
        info: &DISCORD,
        fails: false,
        given,
    }) as Arc<dyn Network>]);
    let which = Which::SignIn(icebreak_protocol::backend::SignInAnswers {
        network: icebreak_model::network::Network::Matrix,
        answers: Vec::new(),
    });
    let (_backend, mut events) =
        Backend::start(runtime.clone(), directory.path().into(), networks, which);
    runtime.block_on(async {
        let Some(Event::Error(error)) = next(&mut events).await else {
            panic!("a refusal");
        };
        assert_eq!(error, "This build of Icebreak has no Matrix sign-in.");
        assert!(next(&mut events).await.is_none());
    });
}

#[test]
fn closing_the_window_closes_every_session_command_stream() {
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let directory = tempfile::tempdir().unwrap();
    let (networks, _taken) = networks(&DISCORD, false);
    let (commands, receiver) = mpsc::unbounded_channel();
    let (events, _events) = mpsc::unbounded_channel();
    drop(commands);
    runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(3),
            run(
                runtime.clone(),
                directory.path().into(),
                networks,
                Which::Saved,
                receiver,
                events,
            ),
        )
        .await
        .expect("no command sender should keep the sessions alive");
    });
}
