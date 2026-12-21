use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use icebreak_protocol::{
    keybinds::{Action, Key, Reach, Shortcut, Status, TALK_SHORTCUT, Watched},
    runtime::BackgroundRuntime,
};
use zbus::{
    Connection,
    zvariant::{OwnedObjectPath, OwnedValue, Value},
};

use super::*;
use crate::keybinds::Toggled;

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

fn watched(id: &str, action: Action, keys: &[(u32, &str)]) -> Watched {
    Watched {
        id: id.into(),
        action,
        keys: Shortcut::new(
            keys.iter()
                .map(|&(scancode, trigger)| Key {
                    scancode,
                    name: trigger.to_uppercase(),
                    trigger: Some(trigger.into()),
                })
                .collect(),
        )
        .unwrap(),
    }
}

/// Waits up to `seconds` for `done`.
fn wait(seconds: u64, what: &str, mut done: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(seconds);
    while !done() {
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A stand-in for xdg-desktop-portal's GlobalShortcuts: it answers each
/// request with Response on the request's path, binds each shortcut to what
/// was preferred, and then presses the first.
struct FakePortal {
    bound: Arc<Mutex<Vec<(String, String)>>>,
    /// The session it made, which presses are signalled for.
    session: Arc<Mutex<Option<OwnedObjectPath>>>,
}

fn sender_part(header: &zbus::message::Header<'_>) -> String {
    header
        .sender()
        .unwrap()
        .trim_start_matches(':')
        .replace('.', "_")
}

fn token(options: &HashMap<String, OwnedValue>, name: &str) -> String {
    let Some(Value::Str(token)) = options.get(name).map(|value| &**value) else {
        panic!("no {name}");
    };
    token.to_string()
}

#[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
impl FakePortal {
    async fn create_session(
        &self,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> OwnedObjectPath {
        let sender = sender_part(&header);
        let request = request_path(&sender, &options);
        let session = format!(
            "{PATH}/session/{sender}/{}",
            token(&options, "session_handle_token")
        );
        *self.session.lock().unwrap() = OwnedObjectPath::try_from(session.clone()).ok();
        let results = HashMap::from([("session_handle", Value::from(session))]);
        respond(connection, &request, results).await;
        request
    }

    async fn bind_shortcuts(
        &self,
        session: OwnedObjectPath,
        shortcuts: Vec<(String, HashMap<String, OwnedValue>)>,
        _parent_window: String,
        options: HashMap<String, OwnedValue>,
        #[zbus(header)] header: zbus::message::Header<'_>,
        #[zbus(connection)] connection: &Connection,
    ) -> OwnedObjectPath {
        let request = request_path(&sender_part(&header), &options);
        let mut bound = Vec::new();
        for (id, details) in &shortcuts {
            let Some(Value::Str(trigger)) = details.get("preferred_trigger").map(|v| &**v) else {
                panic!("no preferred trigger for {id}");
            };
            self.bound
                .lock()
                .unwrap()
                .push((id.clone(), trigger.to_string()));
            bound.push((
                id.clone(),
                HashMap::from([
                    ("description".to_owned(), Value::from("what it does")),
                    (
                        "trigger_description".to_owned(),
                        Value::from(trigger.to_uppercase()),
                    ),
                ]),
            ));
        }
        respond(
            connection,
            &request,
            HashMap::from([("shortcuts", Value::from(bound))]),
        )
        .await;
        let connection = connection.clone();
        let (session, id) = (session.clone(), shortcuts[0].0.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            zbus::block_on(press(&connection, &session, &id, "Activated"));
        });
        request
    }
}

fn request_path(sender: &str, options: &HashMap<String, OwnedValue>) -> OwnedObjectPath {
    let token = token(options, "handle_token");
    OwnedObjectPath::try_from(format!("{PATH}/request/{sender}/{token}")).unwrap()
}

async fn respond(
    connection: &Connection,
    request: &OwnedObjectPath,
    results: HashMap<&str, Value<'_>>,
) {
    connection
        .emit_signal(
            None::<()>,
            request,
            "org.freedesktop.portal.Request",
            "Response",
            &(0u32, results),
        )
        .await
        .unwrap();
}

async fn press(connection: &Connection, session: &OwnedObjectPath, id: &str, signal: &str) {
    let options = HashMap::<&str, Value<'_>>::new();
    connection
        .emit_signal(
            None::<()>,
            PATH,
            SHORTCUTS,
            signal,
            &(session, id, 0u64, options),
        )
        .await
        .unwrap();
}

/// The portal's handshake, each keybind's shortcut, and push to talk and a
/// toggle going down and up. Needs a private session bus, as
/// `dbus-run-session` gives.
#[test]
#[ignore = "needs a private session bus"]
fn the_portal_binds_the_keybinds_and_runs_them() {
    let bound = Arc::new(Mutex::new(Vec::new()));
    let made = Arc::new(Mutex::new(None));
    let server = zbus::blocking::connection::Builder::session()
        .unwrap()
        .name(PORTAL)
        .unwrap()
        .serve_at(
            PATH,
            FakePortal {
                bound: bound.clone(),
                session: made.clone(),
            },
        )
        .unwrap()
        .build()
        .unwrap();
    let keybinds = [
        watched(TALK_SHORTCUT, Action::PushToTalk, &[(47, "v")]),
        watched(
            "keybind-3",
            Action::ToggleDeafen,
            &[(29, "Control_L"), (42, "Shift_L"), (32, "d")],
        ),
    ];
    let told = Arc::new(Mutex::new(Vec::<Status>::new()));
    let heard = told.clone();
    let report: Report = Arc::new(move |status| heard.lock().unwrap().push(status));
    let toggles = Arc::new(Mutex::new(Vec::new()));
    let heard = toggles.clone();
    let toggled: Toggled = Arc::new(move |action| heard.lock().unwrap().push(action));
    let sink = Sink::new(toggled);

    let runtime = BackgroundRuntime::new().unwrap();
    let _watching = start(&keybinds, &runtime, report, sink);
    wait(5, "the shortcut wasn't held", || {
        icebreak_audio::push_to_talk::held()
    });
    assert_eq!(
        *bound.lock().unwrap(),
        [
            ("push-to-talk".to_owned(), "v".to_owned()),
            ("keybind-3".to_owned(), "CTRL+SHIFT+d".to_owned())
        ]
    );
    let status = told.lock().unwrap().last().cloned().unwrap();
    assert_eq!(status.reach, Reach::Desktop);
    assert!(status.talk_note().contains("shortcut V."));
    assert_eq!(
        status.given_note("keybind-3").as_deref(),
        Some("Your desktop gave it the shortcut CTRL+SHIFT+D.")
    );
    let current = told.lock().unwrap().first().cloned().unwrap();
    assert_eq!(current.reach, Reach::Asking, "asking comes first");

    let session = made.lock().unwrap().clone().expect("a session");
    zbus::block_on(press(
        server.inner(),
        &session,
        TALK_SHORTCUT,
        "Deactivated",
    ));
    wait(2, "the key wasn't let go", || {
        !icebreak_audio::push_to_talk::held()
    });
    zbus::block_on(press(server.inner(), &session, "keybind-3", "Activated"));
    zbus::block_on(press(server.inner(), &session, "keybind-3", "Deactivated"));
    wait(2, "the toggle wasn't heard", || {
        !toggles.lock().unwrap().is_empty()
    });
    assert_eq!(*toggles.lock().unwrap(), [Action::ToggleDeafen]);
}
