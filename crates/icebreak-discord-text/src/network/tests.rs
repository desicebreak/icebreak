//! Discord's session against the fake: run them with
//! scripts/test-fake-discord.

use std::{sync::Arc, time::Duration};

use tokio::sync::{mpsc, watch};

use super::DiscordNetwork;
use icebreak_protocol::{
    backend::{CallRegistry, Network, SessionContext, VoiceHandle, Which},
    chat::{AccountEvent, Event},
    runtime::BackgroundRuntime,
};

/// The fake's #general, in its server.
const GENERAL: (&str, &str) = ("1400000000000000100", "1400000000000000102");

#[test]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
fn the_window_signs_in_with_the_linked_account_and_its_calls_are_offered() {
    assert!(
        icebreak_discord_proto::client::test_server().is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let root = tempfile::tempdir().unwrap();
    let saved = DiscordNetwork.saved(root.path());
    assert!(saved.iter().any(|account| account.active), "{saved:?}");

    let (sender, mut events) = mpsc::unbounded_channel();
    let (voice, _voice_commands) = mpsc::unbounded_channel();
    let (_states, states) = watch::channel(Default::default());
    let calls = CallRegistry::default();
    let context = SessionContext {
        root: root.path().into(),
        events: sender,
        voice: VoiceHandle::new(voice, states),
        calls: calls.clone(),
        runtime: runtime.clone(),
        signs_in_window: true,
    };
    let session = DiscordNetwork.start(context, Which::Saved).unwrap();
    runtime.block_on(async {
        let (mut listed, mut connected, mut online) = (false, false, false);
        tokio::time::timeout(Duration::from_secs(10), async {
            while !(listed && connected && online) {
                match events.recv().await.expect("the session ran on") {
                    Event::Account(AccountEvent::Accounts { accounts, active }) => {
                        assert!(accounts.iter().any(|account| account.id == active));
                        listed = true;
                    }
                    Event::Account(AccountEvent::Connected { trusted, .. }) => {
                        assert!(trusted);
                        connected = true;
                    }
                    Event::Account(AccountEvent::View(view)) => online |= view.online(),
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
