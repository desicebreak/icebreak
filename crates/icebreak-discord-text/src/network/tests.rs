//! Discord's session against the fake: run them with
//! scripts/test-fake-discord.

use std::{sync::Arc, time::Duration};

use tokio::sync::{mpsc, watch};

use super::DiscordNetwork;
use icebreak_protocol::{
    backend::{CallRegistry, Network, SessionContext, VoiceHandle, Which},
    chat::{AccountCommand, AccountEvent, Command, Event},
    runtime::BackgroundRuntime,
};

/// The fake's #general, in its server.
const GENERAL: (&str, &str) = ("1400000000000000100", "1400000000000000102");

#[test]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
fn the_window_signs_in_with_the_linked_account_and_its_calls_are_offered() {
    let (runtime, calls, session, mut events) = start(true);
    runtime.block_on(async {
        let (mut listed, mut connected, mut online) = (false, false, false);
        tokio::time::timeout(Duration::from_secs(10), async {
            while !(listed && connected && online) {
                match events.recv().await.expect("the session ran on") {
                    Event::Account(_, AccountEvent::Accounts { accounts, active }) => {
                        assert!(accounts.iter().any(|account| account.id == active));
                        listed = true;
                    }
                    Event::Account(_, AccountEvent::Connected { trusted, .. }) => {
                        assert!(trusted);
                        connected = true;
                    }
                    Event::Account(_, AccountEvent::View(view)) => online |= view.online(),
                    Event::Error(error) => panic!("{error}"),
                    _ => {}
                }
            }
        })
        .await
        .expect("the account listed, signed in and online");
        let general = icebreak_discord_proto::ids::room_id(GENERAL.0, GENERAL.1);
        assert!(
            calls.owner(&general).is_some(),
            "the account offers its calls"
        );
        assert!(calls.owner("!room:matrix.example").is_none());

        // Its commands ending stops it, and takes back its calls.
        drop(session.commands);
        tokio::time::timeout(Duration::from_secs(10), session.task)
            .await
            .expect("the session ends")
            .unwrap();
    });
    assert!(calls.providers().is_empty());
}

#[test]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
fn signing_out_beside_another_network_leaves_the_session_waiting_for_a_link() {
    let (runtime, calls, session, mut events) = start(false);
    let general = icebreak_discord_proto::ids::room_id(GENERAL.0, GENERAL.1);
    runtime.block_on(async {
        until(
            &mut events,
            |event| matches!(event, Event::Account(_, AccountEvent::View(view)) if view.online()),
        )
        .await;
        assert!(calls.owner(&general).is_some());
        let logout = Command::Account(AccountCommand::Logout(
            icebreak_model::network::Network::Discord,
        ));
        session.commands.send(logout).unwrap();
        until(&mut events, |event| {
            matches!(event, Event::Account(_, AccountEvent::LoggedOut))
        })
        .await;
        // No account is left, and the session runs on for the next link.
        until(&mut events, |event| {
            matches!(
                event,
                Event::Account(_, AccountEvent::Accounts { accounts, .. }) if accounts.is_empty()
            )
        })
        .await;
        assert!(calls.owner(&general).is_none(), "its calls went with it");
        assert!(!session.commands.is_closed());
        drop(session.commands);
        tokio::time::timeout(Duration::from_secs(10), session.task)
            .await
            .expect("the session ends")
            .unwrap();
    });
}

/// Starts Discord's session on the fake's linked account, as the window's
/// or beside another network's.
fn start(
    signs_in_window: bool,
) -> (
    Arc<BackgroundRuntime>,
    CallRegistry,
    icebreak_protocol::backend::Session,
    mpsc::UnboundedReceiver<Event>,
) {
    assert!(
        icebreak_discord_proto::client::test_server().is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let root = tempfile::tempdir().unwrap();
    let saved = DiscordNetwork.saved(root.path());
    assert!(saved.iter().any(|account| account.active), "{saved:?}");
    let (sender, events) = mpsc::unbounded_channel();
    let (voice, _voice_commands) = mpsc::unbounded_channel();
    let (_states, states) = watch::channel(Default::default());
    let calls = CallRegistry::default();
    let context = SessionContext {
        root: root.path().into(),
        events: sender,
        voice: VoiceHandle::new(voice, states),
        calls: calls.clone(),
        runtime: runtime.clone(),
        signs_in_window,
    };
    let session = DiscordNetwork.start(context, Which::Saved).unwrap();
    (runtime, calls, session, events)
}

/// Waits for the first event `wanted` matches, failing on an error.
async fn until(events: &mut mpsc::UnboundedReceiver<Event>, wanted: impl Fn(&Event) -> bool) {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match events.recv().await.expect("the session ran on") {
                Event::Error(error) => panic!("{error}"),
                event if wanted(&event) => return,
                _ => {}
            }
        }
    })
    .await
    .expect("the event in time");
}
