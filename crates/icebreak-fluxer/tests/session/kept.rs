//! A login kept across runs, and what is done with a direct message: its
//! picture and reactions.

use std::{sync::Arc, time::Duration};

use icebreak_fluxer::network::FluxerNetwork;
use icebreak_model::{chat::ChatMessage, network::Network, secrets};
use icebreak_protocol::{
    backend::{
        Network as _, Session, SessionContext, SignInAnswers, SignInProgress, VoiceHandle, Which,
    },
    chat::{
        AccountCommand, AccountEvent, Connection, Event, MediaCommand, MediaEvent, RoomCommand,
        RoomEvent,
    },
    runtime::BackgroundRuntime,
};
use tokio::sync::{mpsc, watch};

use super::{control, memory, server};

/// A session, dropped before its runtime, which ends it.
struct Running {
    session: Session,
    events: mpsc::UnboundedReceiver<Event>,
    runtime: Arc<BackgroundRuntime>,
}

impl Running {
    fn start(root: &std::path::Path, which: Which) -> Self {
        let runtime = Arc::new(BackgroundRuntime::new().unwrap());
        let (sender, events) = mpsc::unbounded_channel();
        let (voice, _receiver) = mpsc::unbounded_channel();
        let (_states, states) = watch::channel(Default::default());
        let session = FluxerNetwork
            .start(
                SessionContext {
                    root: root.to_owned(),
                    events: sender,
                    voice: VoiceHandle::new(voice, states),
                    calls: Default::default(),
                    runtime: runtime.clone(),
                    signs_in_window: true,
                },
                which,
            )
            .unwrap();
        Self {
            session,
            events,
            runtime,
        }
    }

    fn within(&mut self, wait: Duration) -> Option<Event> {
        let events = &mut self.events;
        self.runtime
            .block_on(async { tokio::time::timeout(wait, events.recv()).await })
            .ok()
            .flatten()
    }

    fn next(&mut self) -> Event {
        self.within(Duration::from_secs(8)).expect("an event")
    }

    /// The next timeline, past the history's end.
    fn timeline(&mut self) -> Vec<Arc<ChatMessage>> {
        loop {
            match self.next() {
                Event::Room(RoomEvent::Timeline { messages, .. }) => return messages,
                Event::Room(RoomEvent::HistoryLoaded { .. }) => {}
                _ => panic!("expected a timeline"),
            }
        }
    }

    fn send(&self, command: impl Into<icebreak_protocol::chat::Command>) {
        self.session.commands.send(command.into()).unwrap();
    }

    /// The account's view, and the word that follows that it's connected.
    fn view(&mut self) -> Arc<icebreak_protocol::chat::AccountView> {
        let view = match self.next() {
            Event::Account(Network::Fluxer, AccountEvent::View(view)) => view,
            Event::Error(error) => panic!("{error}"),
            _ => panic!("expected the account"),
        };
        assert!(matches!(
            self.next(),
            Event::Account(Network::Fluxer, AccountEvent::Sync(true))
        ));
        view
    }
}

#[test]
#[ignore = "needs testing/fake_fluxer.ts; run scripts/test-fake-fluxer"]
fn a_login_is_kept_and_a_direct_message_takes_a_reaction_and_shows_its_picture() {
    control("POST", "/_control/rate-limit/clear", None);
    let store = memory();
    let root = tempfile::tempdir().unwrap();
    control(
        "POST",
        "/_control/users",
        Some(r#"{"id":"74","username":"kept","password":"testing","token":"session74-secret"}"#),
    );
    control(
        "POST",
        "/_control/dm",
        Some(r#"{"account":"74","channel":"900","user":"99"}"#),
    );
    control(
        "POST",
        "/_control/message",
        Some(
            r#"{"account":"74","channel":"900","author":"99","content":"a picture","picture":true}"#,
        ),
    );

    let mut first = Running::start(
        root.path(),
        Which::SignIn(SignInAnswers {
            network: Network::Fluxer,
            answers: vec![
                ("instance", server()),
                ("identity", "kept".into()),
                ("password", "testing".into()),
            ],
        }),
    );
    assert!(matches!(
        first.next(),
        Event::Account(_, AccountEvent::SignIn(SignInProgress::Done))
    ));
    let view = first.view();
    let signed_in = view.signed_in.as_ref().unwrap();
    assert_eq!(signed_in.storage, secrets::notice());
    let room = view.rooms[0].id.clone();
    assert!(room.starts_with("f:@me:") && view.rooms[0].direct, "{room}");

    first.send(RoomCommand::Open(room.clone()));
    let messages = first.timeline();
    let message = messages.last().unwrap().clone();
    assert_eq!(message.body, "a picture");
    assert!(message.attachments[0].image && message.attachments[0].preview.is_none());
    let item = message.item.clone();

    first.send(RoomCommand::VisibleMessages {
        room: room.clone(),
        items: vec![item.clone()],
        at_end: true,
    });
    let messages = first.timeline();
    let preview = messages.last().unwrap().attachments[0].preview.clone();
    assert!(preview.is_some(), "the picture never came");

    let react = || RoomCommand::React {
        room: room.clone(),
        item: item.clone(),
        key: "👍".into(),
    };
    first.send(react());
    let reaction = first.timeline().last().unwrap().reactions[0].clone();
    assert!(reaction.mine && reaction.count == 1 && reaction.key == "👍");
    first.send(RoomCommand::Reactors {
        room: room.clone(),
        item: item.clone(),
        key: "👍".into(),
        after: None,
        limit: 100,
    });
    let Event::Room(RoomEvent::Reactors {
        result: Ok(reactors),
        ..
    }) = first.next()
    else {
        panic!("missing who reacted")
    };
    assert!(reactors.len() == 1 && reactors[0].me);
    first.send(react());
    assert!(first.timeline().last().unwrap().reactions.is_empty());

    first.send(MediaCommand::ViewImage {
        request: 1,
        room: room.clone(),
        item: item.clone(),
        index: 0,
    });
    assert!(matches!(
        first.next(),
        Event::Media(MediaEvent::Image { picture: Ok(_), .. })
    ));
    let saved = root.path().join("saved.png");
    first.send(MediaCommand::SaveAttachment {
        room: room.clone(),
        item,
        index: 0,
        path: saved.clone(),
    });
    assert!(matches!(
        first.next(),
        Event::Media(MediaEvent::Saved { result: Ok(()), .. })
    ));
    let size = std::fs::metadata(saved).unwrap().len();
    assert_eq!(Some(size), message.attachments[0].size);
    // The media route is asked without the account's token.
    let seen: serde_json::Value =
        serde_json::from_str(&control("GET", "/_control/requests", None)).unwrap();
    let media: Vec<_> = seen
        .as_array()
        .or_else(|| seen["requests"].as_array())
        .expect("the requests seen")
        .iter()
        .filter(|request| request.to_string().contains("/media/attachments/900/"))
        .collect();
    assert!(!media.is_empty());
    assert!(
        media
            .iter()
            .all(|request| !request.to_string().contains("session74-secret")),
        "{media:?}"
    );

    // Closed, as when the app is killed: the next start signs in by itself.
    drop(first);
    let file = std::fs::read_to_string(root.path().join("fluxer.json")).unwrap();
    assert!(!file.contains("session74-secret"), "{file}");
    assert_eq!(FluxerNetwork.saved(root.path()).len(), 1);
    let mut again = Running::start(root.path(), Which::Saved);
    let restored = again.view();
    assert_eq!(restored.user.as_deref(), Some("74"));
    assert_eq!(restored.rooms[0].id, room, "the account keeps its id");

    again.send(AccountCommand::Logout(Network::Fluxer));
    assert!(matches!(
        again.next(),
        Event::Account(_, AccountEvent::LoggedOut)
    ));
    assert!(FluxerNetwork.saved(root.path()).is_empty());
    assert!(
        !store
            .0
            .lock()
            .unwrap()
            .values()
            .any(|token| token == "session74-secret")
    );
    drop(again);
    let mut after = Running::start(root.path(), Which::Saved);
    assert!(after.within(Duration::from_millis(500)).is_none());
    drop(after);

    // A session the instance ended is forgotten, and says so.
    let mut third = Running::start(
        root.path(),
        Which::SignIn(SignInAnswers {
            network: Network::Fluxer,
            answers: vec![
                ("instance", server()),
                ("identity", "kept".into()),
                ("password", "testing".into()),
            ],
        }),
    );
    assert!(matches!(
        third.next(),
        Event::Account(_, AccountEvent::SignIn(SignInProgress::Done))
    ));
    third.view();
    drop(third);
    control(
        "POST",
        "/_control/logout",
        Some(r#"{"token":"session74-secret"}"#),
    );
    let mut ended = Running::start(root.path(), Which::Saved);
    let Event::Error(error) = ended.next() else {
        panic!("expected why the saved session ended")
    };
    assert!(error.contains("Sign in again"), "{error}");
    assert!(FluxerNetwork.saved(root.path()).is_empty());
}

#[test]
#[ignore = "needs testing/fake_fluxer.ts; run scripts/test-fake-fluxer"]
fn a_saved_login_out_of_reach_stays_shown_until_the_network_returns() {
    control("POST", "/_control/rate-limit/clear", None);
    memory();
    let root = tempfile::tempdir().unwrap();
    control(
        "POST",
        "/_control/users",
        Some(r#"{"id":"75","username":"away","password":"testing","token":"session75-secret"}"#),
    );
    let mut first = Running::start(
        root.path(),
        Which::SignIn(SignInAnswers {
            network: Network::Fluxer,
            answers: vec![
                ("instance", server()),
                ("identity", "away".into()),
                ("password", "testing".into()),
            ],
        }),
    );
    assert!(matches!(
        first.next(),
        Event::Account(_, AccountEvent::SignIn(SignInProgress::Done))
    ));
    let name = first.view().signed_in.as_ref().unwrap().user.clone();
    drop(first);

    control("POST", "/_control/down", Some("true"));
    let mut later = Running::start(root.path(), Which::Saved);
    let Event::Account(Network::Fluxer, AccountEvent::View(view)) = later.next() else {
        panic!("expected the account, shown while out of reach");
    };
    assert_eq!(view.signed_in.as_ref().unwrap().user, name);
    assert!(matches!(view.status, Connection::Offline(_)) && view.rooms.is_empty());
    assert!(matches!(
        later.next(),
        Event::Account(_, AccountEvent::Sync(false))
    ));
    // Nothing more is said of the tries that fail meanwhile.
    assert!(later.within(Duration::from_secs(4)).is_none());

    control("POST", "/_control/down", Some("false"));
    icebreak_model::link::available();
    let view = later.view();
    assert_eq!(view.status, Connection::Online);
    assert_eq!(view.signed_in.as_ref().unwrap().user, name);
}
