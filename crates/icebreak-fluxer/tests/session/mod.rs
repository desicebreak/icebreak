//! Exercise the same session API as the window.
use super::{control, server};
use icebreak_model::secrets::{self, Secrets};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::Duration,
};

mod kept;

/// The credential store these tests install, so none touches the machine's.
#[derive(Clone, Copy)]
struct Memory(&'static Mutex<HashMap<String, String>>);

impl Secrets for Memory {
    fn read(&self, name: &str) -> anyhow::Result<Option<String>> {
        Ok(self.0.lock().unwrap().get(name).cloned())
    }
    fn write(&self, name: &str, value: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().insert(name.into(), value.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

fn memory() -> Memory {
    static STORE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let store = Memory(STORE.get_or_init(Default::default));
    secrets::install(Box::new(store));
    store
}

#[test]
#[ignore = "needs testing/fake_fluxer.ts; run scripts/test-fake-fluxer"]
fn the_network_signs_in_opens_a_channel_and_sends() {
    run(false);
}

#[test]
#[ignore = "needs testing/fake_fluxer.ts; run scripts/test-fake-fluxer"]
fn the_network_retries_a_second_factor_without_the_password() {
    run(true);
}

fn run(mfa: bool) {
    use icebreak_fluxer::network::FluxerNetwork;
    use icebreak_model::network::Network;
    use icebreak_protocol::{
        backend::{
            Network as _, SessionContext, SignInAnswers, SignInProgress, VoiceHandle, Which,
        },
        chat::{AccountCommand, AccountEvent, Event, RoomCommand, RoomEvent},
        runtime::BackgroundRuntime,
    };
    use std::sync::Arc;
    use tokio::sync::{mpsc, watch};
    control("POST", "/_control/rate-limit/clear", None);
    memory();
    let root = tempfile::tempdir().unwrap();
    let user = if mfa { "73" } else { "72" };
    let name = if mfa { "rune-mfa" } else { "rune" };
    control("POST", "/_control/users", Some(&serde_json::json!({
        "id": user, "username": name, "password": "testing", "token": format!("session{user}")
    }).to_string()));
    if mfa {
        control(
            "POST",
            "/_control/mfa",
            Some(r#"{"token":"session73","code":"123456"}"#),
        );
    }
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let (sender, mut events) = mpsc::unbounded_channel();
    let (voice, _receiver) = mpsc::unbounded_channel();
    let (_states, states) = watch::channel(Default::default());
    let session = FluxerNetwork
        .start(
            SessionContext {
                root: root.path().to_owned(),
                events: sender,
                voice: VoiceHandle::new(voice, states),
                calls: Default::default(),
                runtime: runtime.clone(),
                signs_in_window: true,
            },
            Which::SignIn(SignInAnswers {
                network: Network::Fluxer,
                answers: vec![
                    ("instance", server()),
                    ("identity", name.into()),
                    ("password", "testing".into()),
                ],
            }),
        )
        .unwrap();
    let mut next = || {
        runtime.block_on(async {
            tokio::time::timeout(Duration::from_secs(8), events.recv())
                .await
                .unwrap()
                .unwrap()
        })
    };
    if mfa {
        use icebreak_protocol::backend::{CODE, SignInChallenge};
        let send = |code: &str| {
            session
                .commands
                .send(
                    AccountCommand::SignIn(SignInAnswers {
                        network: Network::Fluxer,
                        answers: vec![(CODE, code.to_owned())],
                    })
                    .into(),
                )
                .unwrap();
        };
        assert!(matches!(
            next(),
            Event::Account(
                Network::Fluxer,
                AccountEvent::SignIn(SignInProgress::Challenge(SignInChallenge {
                    error: None,
                    ..
                }))
            )
        ));
        send("000000");
        assert!(matches!(
            next(),
            Event::Account(
                Network::Fluxer,
                AccountEvent::SignIn(SignInProgress::Challenge(SignInChallenge {
                    error: Some(_),
                    ..
                }))
            )
        ));
        send("123456");
    }
    match next() {
        Event::Account(Network::Fluxer, AccountEvent::SignIn(SignInProgress::Done)) => {}
        Event::Account(_, AccountEvent::SignIn(SignInProgress::Failed(error))) => panic!("{error}"),
        _ => panic!("expected sign-in result"),
    }
    let Event::Account(_, AccountEvent::View(view)) = next() else {
        panic!("missing account")
    };
    assert!(matches!(
        next(),
        Event::Account(Network::Fluxer, AccountEvent::Sync(true))
    ));
    assert_eq!(view.user.as_deref(), Some(user));
    assert_eq!(view.servers.len(), 2);
    if mfa {
        return;
    }
    let room = view.servers[0].channels[0].clone();
    assert_eq!(view.rooms[0].id, room);
    session
        .commands
        .send(RoomCommand::Open(room.clone()).into())
        .unwrap();
    let Event::Room(RoomEvent::Timeline { messages, .. }) = next() else {
        panic!("missing history")
    };
    assert!(!messages.is_empty());
    assert!(matches!(
        next(),
        Event::Room(RoomEvent::HistoryLoaded { .. })
    ));
    assert!((1_788_000_000..1_789_000_000).contains(&messages[0].timestamp));
    session
        .commands
        .send(
            RoomCommand::Send {
                room,
                body: "hello from Rune".into(),
                reply: None,
                files: vec![],
                options: Default::default(),
            }
            .into(),
        )
        .unwrap();
    assert!(matches!(
        next(),
        Event::Room(RoomEvent::SendResult { result: Ok(()), .. })
    ));
    let Event::Room(RoomEvent::Timeline { messages, .. }) = next() else {
        panic!("missing new message")
    };
    assert!(
        messages
            .last()
            .is_some_and(|last| last.own && last.body == "hello from Rune")
    );
    assert!(matches!(
        next(),
        Event::Room(RoomEvent::HistoryLoaded { .. })
    ));
    let second = view.servers[0].channels[1].clone();
    session
        .commands
        .send(RoomCommand::Open(second.clone()).into())
        .unwrap();
    let Event::Room(RoomEvent::Timeline { messages, .. }) = next() else {
        panic!("missing newest page")
    };
    assert_eq!(messages.len(), 50);
    let first = messages[0].clone();
    assert!(matches!(
        next(),
        Event::Room(RoomEvent::HistoryLoaded { .. })
    ));
    session
        .commands
        .send(RoomCommand::Earlier(second).into())
        .unwrap();
    let Event::Room(RoomEvent::Timeline { messages, .. }) = next() else {
        panic!("missing older page")
    };
    assert_eq!(messages.len(), 70);
    assert_eq!(messages[0].body, "number 1");
    assert!(Arc::ptr_eq(&messages[20], &first));
    assert!(matches!(
        next(),
        Event::Room(RoomEvent::HistoryLoaded { .. })
    ));
    session
        .commands
        .send(AccountCommand::Logout(Network::Fluxer).into())
        .unwrap();
    assert!(matches!(
        next(),
        Event::Account(Network::Fluxer, AccountEvent::LoggedOut)
    ));
}
