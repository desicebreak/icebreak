//! Live tests of the backend with Matrix and Discord beside each other.
//! They need `scripts/test-stack up`, and the fake Discord for the Discord half.
#![cfg(all(feature = "matrix", feature = "discord"))]
// Matrix sync's encrypted-event futures exceed rustc's default trait depth.
#![recursion_limit = "256"]

use std::{path::Path, sync::Arc, time::Duration};

use icebreak_core::backend::Backend;
use icebreak_matrix::{
    live_fixtures::{HOMESERVER, PASSWORD, encrypted_room, register, say},
    session::Session,
};
use icebreak_model::chat::*;
use icebreak_protocol::{
    backend::{Network, Which},
    chat::*,
    runtime::BackgroundRuntime,
};
use tokio::sync::mpsc::UnboundedReceiver;

async fn receive<T>(
    events: &mut UnboundedReceiver<Event>,
    mut select: impl FnMut(Event) -> Option<T>,
) -> T {
    tokio::time::timeout(Duration::from_secs(25), async {
        while let Some(event) = events.recv().await {
            if let Some(value) = select(event) {
                return value;
            }
        }
        panic!("the backend stopped before the expected event");
    })
    .await
    .expect("no expected event in time")
}

/// Wait for a timeline publication whose messages satisfy `check`.
async fn timeline_where(
    events: &mut UnboundedReceiver<Event>,
    mut check: impl FnMut(&[Arc<ChatMessage>]) -> bool,
) -> Vec<Arc<ChatMessage>> {
    receive(events, |event| match event {
        Event::Room(RoomEvent::Timeline { messages, .. }) if check(&messages) => Some(messages),
        Event::Room(RoomEvent::RoomError { message, .. }) => panic!("{message}"),
        _ => None,
    })
    .await
}

/// Start the backend with Matrix's saved session first and Discord beside
/// it, as the window does, and wait until both are online, Matrix trusted.
/// Each comes online in its own time, Discord often first.
async fn start(
    runtime: &Arc<BackgroundRuntime>,
    root: &Path,
) -> (Backend, UnboundedReceiver<Event>) {
    let networks: Arc<[Arc<dyn Network>]> = Arc::new([
        Arc::new(icebreak_matrix::chat::MatrixNetwork),
        Arc::new(icebreak_discord_text::network::DiscordNetwork),
    ]);
    let (backend, mut events) =
        Backend::start(runtime.clone(), root.to_owned(), networks, Which::Saved);
    use icebreak_model::network::Network::{Discord, Matrix};
    let (mut matrix, mut discord) = (false, false);
    receive(&mut events, |event| {
        match event {
            Event::Account(Matrix, AccountEvent::View(view)) => {
                let trusted = view.signed_in.as_ref().is_some_and(|signed| signed.trusted);
                matrix = trusted && view.online();
            }
            Event::Account(Discord, AccountEvent::View(view)) => discord = view.online(),
            Event::Error(error) => panic!("{error}"),
            _ => {}
        }
        (matrix && discord).then_some(())
    })
    .await;
    (backend, events)
}

/// Opening a Discord channel closes the Matrix room that was open, so
/// that room's new messages stay unread. Run it with the fake Discord:
/// `bun testing/fake_discord.ts --port 18400` and
/// `ICEBREAK_DISCORD_TEST_SERVER=http://127.0.0.1:18400`.
#[test]
#[ignore = "requires scripts/test-stack up and testing/fake_discord.ts; creates disposable accounts"]
fn opening_a_discord_channel_leaves_the_matrix_room_unread() {
    assert!(
        std::env::var_os("ICEBREAK_DISCORD_TEST_SERVER").is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    let _ = icebreak_core::init_tls();
    icebreak_core::logging::init();
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("alice");
        let alice = Session::login(data.clone(), HOMESERVER, &register().await, PASSWORD)
            .await
            .unwrap();
        let bob = Session::login(
            root.path().join("bob"),
            HOMESERVER,
            &register().await,
            PASSWORD,
        )
        .await
        .unwrap();
        alice.synchronize().await.unwrap();
        bob.synchronize().await.unwrap();
        let encrypted = encrypted_room(&alice, "Left for Discord").await;
        alice
            .client
            .get_room(&encrypted)
            .unwrap()
            .invite_user_by_id(bob.client.user_id().unwrap())
            .await
            .unwrap();
        bob.client.join_room_by_id(&encrypted).await.unwrap();
        alice.synchronize().await.unwrap();
        drop(alice);
        let (backend, mut events) = start(&runtime, &data).await;
        assert!(
            backend
                .send(Command::Room(RoomCommand::Open(encrypted.to_string())))
                .is_ok()
        );
        timeline_where(&mut events, |_| true).await;
        // The fake's #general.
        let general =
            icebreak_discord_text::discord::room_id("1400000000000000100", "1400000000000000102");
        assert!(
            backend
                .send(Command::Room(RoomCommand::Open(general.clone())))
                .is_ok()
        );
        receive(&mut events, |event| match event {
            Event::Room(RoomEvent::Timeline { room, .. }) if room == general => Some(()),
            Event::Room(RoomEvent::RoomError { message, .. }) => panic!("{message}"),
            _ => None,
        })
        .await;

        bob.synchronize().await.unwrap();
        say(&bob, &encrypted, "while on Discord").await;
        let unread = |index: &AccountView| {
            index
                .rooms
                .iter()
                .find(|room| room.id == encrypted.as_str())
                .map(|room| room.unread)
        };
        // A room still open would show the message, then read it. What it
        // was still loading as it closed may come in after; that's older.
        let shown = "the closed Matrix room showed a new message";
        let new = |room: &str, messages: &[Arc<ChatMessage>]| {
            room == encrypted.as_str()
                && messages
                    .iter()
                    .any(|message| message.body == "while on Discord")
        };
        receive(&mut events, |event| match event {
            Event::Account(_, AccountEvent::View(index)) if unread(&index) > Some(0) => Some(()),
            Event::Room(RoomEvent::Timeline { room, messages, .. }) if new(&room, &messages) => {
                panic!("{shown}")
            }
            _ => None,
        })
        .await;
        let settle = tokio::time::sleep(Duration::from_secs(3));
        tokio::pin!(settle);
        loop {
            tokio::select! {
                () = &mut settle => break,
                event = events.recv() => match event.expect("the backend stopped") {
                    Event::Room(RoomEvent::Timeline { room, messages, .. })
                        if new(&room, &messages) =>
                    {
                        panic!("{shown}")
                    }
                    Event::Account(_, AccountEvent::View(index)) if unread(&index) == Some(0) => {
                        panic!("the closed Matrix room was marked read")
                    }
                    _ => {}
                },
            }
        }
        // Dropping the backend ends both sessions.
        drop(backend);
        tokio::time::timeout(Duration::from_secs(10), async {
            while events.recv().await.is_some() {}
        })
        .await
        .unwrap();
    });
}
