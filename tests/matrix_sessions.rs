//! Matrix's session through the backend, as the window starts it: signing
//! in, restoring the saved session, and signing out, after which nothing
//! of the client is left. They need
//! `scripts/test-stack up`.
#![cfg(feature = "matrix")]
// Matrix sync's encrypted-event futures exceed rustc's default trait depth.
#![recursion_limit = "256"]

use std::{path::Path, sync::Arc, time::Duration};

use icebreak_core::{backend::Backend, chat::Networks};
use icebreak_matrix::{
    chat::MatrixNetwork,
    live_fixtures::{HOMESERVER, PASSWORD, register},
};
use icebreak_protocol::{
    backend::{Network, SignInAnswers, Which},
    chat::{AccountCommand, AccountEvent, Command, Event},
    runtime::BackgroundRuntime,
};
use tokio::sync::mpsc::UnboundedReceiver;

const WAIT: Duration = Duration::from_secs(25);

/// The first event `select` picks, failing on an error.
async fn receive<T>(
    events: &mut UnboundedReceiver<Event>,
    mut select: impl FnMut(Event) -> Option<T>,
) -> T {
    tokio::time::timeout(WAIT, async {
        while let Some(event) = events.recv().await {
            if let Event::Error(error) = &event {
                panic!("{error}");
            }
            if let Some(value) = select(event) {
                return value;
            }
        }
        panic!("the backend stopped before the expected event");
    })
    .await
    .expect("no expected event in time")
}

/// Waits until Matrix has signed in and its sync runs.
async fn syncing(events: &mut UnboundedReceiver<Event>) {
    receive(events, |event| match event {
        Event::Account(_, AccountEvent::View(view)) => view.signed_in.as_ref().map(drop),
        _ => None,
    })
    .await;
    receive(events, |event| {
        matches!(event, Event::Account(_, AccountEvent::Sync(true))).then_some(())
    })
    .await;
}

fn active(network: &dyn Network, root: &Path) -> bool {
    network.saved(root).iter().any(|account| account.active)
}

#[test]
#[ignore = "requires scripts/test-stack up; creates a disposable account"]
fn signs_in_restores_and_signs_out_through_the_backend() {
    let _ = icebreak_core::init_tls();
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    // A folder Matrix makes, so that only its owner reads it.
    let folder = tempfile::tempdir().unwrap();
    let root = &folder.path().join("data");
    let networks: Networks = Arc::new([Arc::new(MatrixNetwork) as Arc<dyn Network>]);
    let matrix = networks[0].as_ref();
    assert!(!active(matrix, root));
    runtime.block_on(async {
        let username = register().await;
        let which = Which::SignIn(SignInAnswers {
            network: icebreak_model::network::Network::Matrix,
            answers: vec![
                ("homeserver", HOMESERVER.into()),
                ("username", username),
                ("password", PASSWORD.into()),
            ],
        });
        let (backend, mut events) =
            Backend::start(runtime.clone(), root.into(), networks.clone(), which);
        syncing(&mut events).await;
        // Closing the window keeps the session, and stops everything.
        drop(backend);
        tokio::time::timeout(WAIT, async { while events.recv().await.is_some() {} })
            .await
            .expect("the backend ends");
        assert!(active(matrix, root), "the session is saved");

        let (backend, mut events) =
            Backend::start(runtime.clone(), root.into(), networks.clone(), Which::Saved);
        syncing(&mut events).await;
        // Sliding sync runs a while first: the SDK's tasks it starts are
        // what kept a signed-out client alive.
        tokio::time::sleep(Duration::from_secs(3)).await;
        let logout = || {
            Command::Account(AccountCommand::Logout(
                icebreak_model::network::Network::Matrix,
            ))
        };
        assert!(backend.send(logout()).is_ok());
        receive(&mut events, |event| {
            matches!(event, Event::Account(_, AccountEvent::LoggedOut)).then_some(())
        })
        .await;
        // Signing the window's account out ends the backend, which takes
        // no more commands.
        tokio::time::timeout(WAIT, async {
            while backend.send(logout()).is_ok() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("the backend ends");
        assert!(!active(matrix, root), "the session is forgotten");
        // The client, and the event sender its notification handler holds,
        // go with it: the event stream closes.
        tokio::time::timeout(Duration::from_secs(5), async {
            while events.recv().await.is_some() {}
        })
        .await
        .expect("the signed-out client lets go of the event stream");
    });
}
