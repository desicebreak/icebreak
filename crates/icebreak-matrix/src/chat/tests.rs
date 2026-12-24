//! The Matrix chat's tests: the mentions, and the live tests that need `scripts/test-stack up`.

use super::*;
use crate::live_fixtures::{HOMESERVER, encrypted_room, register};
use icebreak_model::chat::{PREVIEW_HEIGHT, PREVIEW_WIDTH};
use matrix_sdk::ruma::{
    api::client::room::{create_room, get_room_event},
    events::room::message::RoomMessageEventContent,
    serde::Raw,
};

#[test]
fn mentions_are_the_people_linked() {
    let mentions = mentioned(
        "[Sam](https://matrix.to/#/@sam:test) and [Riley](https://matrix.to/#/@riley:test), \
         not [a room](https://matrix.to/#/#games:test)",
    );
    let users: Vec<_> = mentions.user_ids.iter().map(|user| user.as_str()).collect();
    assert_eq!(users, ["@riley:test", "@sam:test"]);
    assert!(!mentions.room);
}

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
        panic!("chat worker stopped before the expected event");
    })
    .await
    .expect("chat event deadline exceeded")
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

async fn opened(session: &Session, id: &OwnedRoomId) -> OpenRoom {
    let room = session.client.get_room(id).unwrap();
    OpenRoom {
        timeline: Arc::new(TimelineBuilder::new(&room).build().await.unwrap()),
        focused: false,
        start: false,
        pictures: HashMap::new(),
        requested: HashSet::new(),
        visible: HashSet::new(),
        rendered: HashMap::new(),
        tasks: JoinSet::new(),
        members: None,
    }
}

async fn create_space(session: &Session, name: &str, children: &[&OwnedRoomId]) -> OwnedRoomId {
    let mut request = create_room::v3::Request::new();
    request.name = Some(name.into());
    request.creation_content =
        Some(Raw::from_json_string(serde_json::json!({"type":"m.space"}).to_string()).unwrap());
    request.initial_state = children
        .iter()
        .map(|id| {
            Raw::from_json_string(
                serde_json::json!({
                    "type":"m.space.child", "state_key":id, "content":{"via":["synapse"]}
                })
                .to_string(),
            )
            .unwrap()
        })
        .collect();
    session
        .client
        .create_room(request)
        .await
        .unwrap()
        .room_id()
        .to_owned()
}

/// Start the chat actor on a saved session and wait until it syncs.
async fn start(
    root: &Path,
) -> (
    UnboundedSender<Command>,
    UnboundedReceiver<Event>,
    tokio::task::JoinHandle<()>,
) {
    let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
    let (sender, mut events) = tokio::sync::mpsc::unbounded_channel();
    let actor = tokio::spawn(crate::test_support::run(
        root.to_owned(),
        icebreak_protocol::backend::Which::Saved,
        receiver,
        sender,
    ));
    let trusted = receive(&mut events, |event| match event {
        Event::Account(Network::Matrix, AccountEvent::View(view)) => {
            view.signed_in.as_ref().map(|signed_in| signed_in.trusted)
        }
        Event::Error(error) => panic!("{error}"),
        _ => None,
    })
    .await;
    assert!(trusted);
    (commands, events, actor)
}

/// A loopback TCP relay to the local homeserver that tests can take offline.
struct Relay {
    port: u16,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Relay {
    async fn new() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut relay = Self { port, task: None };
        relay.serve(listener);
        relay
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn serve(&mut self, listener: tokio::net::TcpListener) {
        self.task = Some(tokio::spawn(async move {
            let mut connections = JoinSet::new();
            loop {
                let Ok((mut inbound, _)) = listener.accept().await else {
                    break;
                };
                connections.spawn(async move {
                    if let Ok(mut outbound) =
                        tokio::net::TcpStream::connect("127.0.0.1:18008").await
                    {
                        let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
                    }
                });
            }
        }));
    }

    /// Close the listener and every open connection, as a lost network does.
    fn down(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }

    async fn up(&mut self) {
        for _ in 0..50 {
            if let Ok(listener) = tokio::net::TcpListener::bind(("127.0.0.1", self.port)).await {
                self.serve(listener);
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("could not reopen the relay port");
    }
}

#[test]
#[ignore = "requires scripts/test-stack up; creates disposable accounts"]
fn encrypted_chat_restore_send_retry_and_security_gates() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let account = register().await;
        let session = Session::login(
            root.path().join("first"),
            HOMESERVER,
            &account,
            "talk-test-only",
        )
        .await
        .unwrap();
        session.synchronize().await.unwrap();
        assert!(session.device_is_trusted().await.unwrap());
        let encrypted = encrypted_room(&session, "Chat integration").await;
        let plain = session
            .client
            .create_room(create_room::v3::Request::new())
            .await
            .unwrap()
            .room_id()
            .to_owned();
        let first_server = create_space(&session, "First server", &[&encrypted]).await;
        let second_server = create_space(&session, "Second server", &[&plain]).await;
        // Flatten joined subspaces, tolerate cycles, and list shared channels only once.
        let nested = create_space(&session, "Nested space", &[&first_server, &encrypted]).await;
        session
            .client
            .get_room(&first_server)
            .unwrap()
            .send_state_event_for_key(
                &nested,
                SpaceChildEventContent::new(vec![
                    matrix_sdk::ruma::server_name!("synapse").to_owned(),
                ]),
            )
            .await
            .unwrap();
        session.synchronize().await.unwrap();
        let index = room_index(&session.client, &mut Powers::watch(&session.client)).await;
        assert_eq!(index.servers.len(), 3);
        assert!(index.rooms.iter().all(|room| {
            ![&first_server, &second_server, &nested]
                .iter()
                .any(|id| room.id == id.as_str())
        }));
        for server in &index.servers {
            let expected = if server.id == second_server.as_str() {
                &plain
            } else {
                &encrypted
            };
            assert_eq!(server.channels, vec![expected.to_string()]);
        }
        let plain_room = opened(&session, &plain).await;
        assert!(
            send(
                &session,
                Some(&plain_room),
                plain.as_str(),
                "must not send",
                None
            )
            .await
            .is_err()
        );
        assert!(
            attach(
                &session,
                Some(&plain_room),
                plain.as_str(),
                Path::new("Cargo.toml"),
                "Cargo.toml".into(),
            )
            .await
            .is_err()
        );
        drop(plain_room);
        let unverified = Session::login(
            root.path().join("second"),
            HOMESERVER,
            &account,
            "talk-test-only",
        )
        .await
        .unwrap();
        unverified.synchronize().await.unwrap();
        assert!(!unverified.device_is_trusted().await.unwrap());
        let unverified_room = opened(&unverified, &encrypted).await;
        assert!(
            send(
                &unverified,
                Some(&unverified_room),
                encrypted.as_str(),
                "must not send",
                None
            )
            .await
            .is_err()
        );
        drop(unverified_room);
        let client = session.client.clone();
        let user = client.user_id().unwrap().to_string();
        // Keep no Session/Room lease alive while the actor acquires the store.
        drop(session);
        drop(client);
        let (commands, mut events, actor) = start(&root.path().join("first")).await;
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::View(index))
                if index.rooms.iter().any(|room| room.id == encrypted.as_str()) =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::Sync(true)) => Some(()),
            _ => None,
        })
        .await;
        // A relation update from another device must refresh the live server index.
        unverified
            .client
            .get_room(&second_server)
            .unwrap()
            .send_state_event_for_key(&plain, SpaceChildEventContent::new(vec![]))
            .await
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::View(index))
                if index.servers.iter().any(|server| {
                    server.id == second_server.as_str() && server.channels.is_empty()
                }) =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(encrypted.to_string())))
            .unwrap();
        // Opening a room publishes its timeline and, separately, its members.
        let (mut opened, mut members) = (false, None);
        while !opened || members.is_none() {
            receive(&mut events, |event| match event {
                Event::Room(RoomEvent::Timeline { room, .. }) if room == encrypted.as_str() => {
                    opened = true;
                    Some(())
                }
                Event::People(PeopleEvent::Members {
                    room,
                    members: list,
                }) if room == encrypted.as_str() => {
                    members = Some(list);
                    Some(())
                }
                _ => None,
            })
            .await;
        }
        let members = members.unwrap().expect("the member list loads");
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].id, user);
        assert_eq!(
            members[0].role,
            Role::Admin,
            "a room's creator is its admin"
        );
        commands
            .send(Command::Room(RoomCommand::Send {
                room: encrypted.to_string(),
                body: "encrypted chat round trip".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        receive(&mut events, |event| match event {
            Event::Room(RoomEvent::SendResult { result, .. }) => {
                assert!(result.is_ok());
                Some(())
            }
            _ => None,
        })
        .await;
        let messages = timeline_where(&mut events, |messages| {
            messages.iter().any(|m| {
                m.body == "encrypted chat round trip"
                    && m.delivery == Delivery::Sent
                    && m.item.starts_with("e:")
            })
        })
        .await;
        assert_eq!(
            messages
                .iter()
                .filter(|m| m.body == "encrypted chat round trip")
                .count(),
            1
        );
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();
        unverified.logout().await.unwrap();
        drop(unverified);
        let restored = Session::restore(root.path().join("first")).await.unwrap();
        restored.synchronize().await.unwrap();
        let room = restored.client.get_room(&encrypted).unwrap();
        let sent = room
            .send(RoomMessageEventContent::text_plain("wire encryption check"))
            .await
            .unwrap();
        let raw = restored
            .client
            .send(get_room_event::v3::Request::new(
                encrypted.clone(),
                sent.response.event_id.clone(),
            ))
            .await
            .unwrap();
        assert_eq!(
            raw.event.get_field::<String>("type").unwrap().as_deref(),
            Some("m.room.encrypted")
        );
        let decrypted = room.event(&sent.response.event_id, None).await.unwrap();
        assert_eq!(
            decrypted
                .raw()
                .get_field::<String>("type")
                .unwrap()
                .as_deref(),
            Some("m.room.message")
        );
        drop(room);
        restored.logout().await.unwrap();
        assert!(!root.path().join("first/active.toml").exists());
    });
}

#[test]
#[ignore = "requires scripts/test-stack up; creates disposable accounts"]
fn opening_a_room_shows_messages_missed_while_it_was_closed() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("alice");
        let alice = Session::login(
            data.clone(),
            HOMESERVER,
            &register().await,
            "talk-test-only",
        )
        .await
        .unwrap();
        let bob_account = register().await;
        let bob = Session::login(
            root.path().join("bob"),
            HOMESERVER,
            &bob_account,
            "talk-test-only",
        )
        .await
        .unwrap();
        alice.synchronize().await.unwrap();
        bob.synchronize().await.unwrap();
        let encrypted = encrypted_room(&alice, "Missed messages").await;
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
        let (commands, mut events, actor) = start(&data).await;
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::Sync(true)) => Some(()),
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(encrypted.to_string())))
            .unwrap();
        timeline_where(&mut events, |_| true).await;
        commands
            .send(Command::Room(RoomCommand::Send {
                room: encrypted.to_string(),
                body: "before closing".into(),
                reply: None,
                options: Default::default(),
                files: vec![],
            }))
            .unwrap();
        timeline_where(&mut events, |messages| {
            messages
                .iter()
                .any(|m| m.body == "before closing" && m.delivery == Delivery::Sent)
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::CloseRoom))
            .unwrap();
        bob.synchronize().await.unwrap();
        let room = bob.client.get_room(&encrypted).unwrap();
        let missed: Vec<String> = (1..=8).map(|n| format!("missed {n}")).collect();
        for body in &missed {
            room.send(RoomMessageEventContentWithoutRelation::text_plain(body).with_relation(None))
                .await
                .unwrap();
        }
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::View(index))
                if index
                    .rooms
                    .iter()
                    .any(|r| r.id == encrypted.as_str() && r.unread > 0) =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
        commands
            .send(Command::Room(RoomCommand::Open(encrypted.to_string())))
            .unwrap();
        let messages = timeline_where(&mut events, |messages| {
            messages.iter().any(|m| m.body == "missed 8")
        })
        .await;
        let bodies: Vec<&str> = messages.iter().map(|m| m.body.as_str()).collect();
        let start = bodies
            .iter()
            .position(|body| *body == "before closing")
            .expect("history before the gap");
        assert_eq!(
            &bodies[start + 1..],
            missed
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .as_slice(),
            "{bodies:?}"
        );
        // Showing the room reads it.
        receive(&mut events, |event| match event {
            Event::Account(Network::Matrix, AccountEvent::View(index))
                if index
                    .rooms
                    .iter()
                    .any(|r| r.id == encrypted.as_str() && r.unread == 0) =>
            {
                Some(())
            }
            _ => None,
        })
        .await;
        drop(commands);
        tokio::time::timeout(Duration::from_secs(10), actor)
            .await
            .unwrap()
            .unwrap();
    });
}

mod composing;
mod fixture;
mod timeline;
