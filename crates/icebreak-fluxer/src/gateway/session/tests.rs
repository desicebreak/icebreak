use super::*;
use serde_json::json;

fn envelope(sequence: u64, name: &str) -> Envelope {
    Envelope {
        op: Opcode::Dispatch.number(),
        d: Some(json!({"id": sequence.to_string()})),
        s: Some(sequence),
        t: Some(name.to_owned()),
    }
}

fn alive() -> (Session, Instant) {
    let now = Instant::now();
    let mut session = Session::new(4, 2);
    session.hello(41_250, 0.0, now).expect("Hello");
    (session, now)
}

#[test]
fn hello_starts_the_heartbeat_clock_and_bounds_it() {
    let now = Instant::now();
    let mut session = Session::new(4, 2);
    assert_eq!(session.state(), State::Connecting);
    assert!(session.heartbeat_due(now).is_none());

    session.hello(1_000, 0.0, now).unwrap();
    assert_eq!(session.state(), State::Alive);
    assert_eq!(session.heartbeat_interval(), Duration::from_millis(1_000));
    // Jitter at zero beats halfway through the interval, not at once.
    assert!(
        session
            .heartbeat_due(now + Duration::from_millis(499))
            .is_none()
    );
    let heartbeat = session
        .heartbeat_due(now + Duration::from_millis(500))
        .expect("due");
    assert_eq!(heartbeat, Command::Heartbeat { sequence: None });
    assert!(session.is_awaiting_ack());

    session.heartbeat_ack();
    assert!(!session.is_awaiting_ack());

    // Hello twice, on a live connection, is a protocol error.
    assert!(session.hello(1_000, 0.0, now).is_err());
    // Jitter at one waits the whole interval.
    let mut slow = Session::new(4, 2);
    slow.hello(1_000, 1.0, now).unwrap();
    assert!(
        slow.heartbeat_due(now + Duration::from_millis(999))
            .is_none()
    );
    // A zero interval is not a busy loop.
    let mut fast = Session::new(4, 2);
    fast.hello(0, 0.0, now).unwrap();
    assert_eq!(fast.heartbeat_interval(), Duration::from_millis(1));
}

#[test]
fn a_sequence_is_acknowledged_only_once_the_tracker_applied_it() {
    let (mut session, now) = alive();
    session.ready(Some("session".to_owned())).unwrap();
    assert_eq!(session.state(), State::Ready);

    assert_eq!(session.dispatch(1, envelope(1, "MESSAGE_CREATE")), Some(1));
    // Received but not applied: a heartbeat still names nothing, and a
    // resume would replay it.
    assert_eq!(session.acknowledged(), None);
    assert_eq!(session.replay().len(), 1);

    session.applied(1);
    assert_eq!(session.acknowledged(), Some(1));
    assert!(session.replay().is_empty());

    let heartbeat = session
        .heartbeat_due(now + Duration::from_secs(60))
        .unwrap();
    assert_eq!(heartbeat, Command::Heartbeat { sequence: Some(1) });
}

#[test]
fn a_repeated_or_old_dispatch_is_not_applied_twice() {
    let (mut session, _) = alive();
    session.ready(None).unwrap();
    assert_eq!(session.dispatch(2, envelope(2, "A")), Some(2));
    session.applied(2);
    assert_eq!(session.dispatch(2, envelope(2, "A")), None);
    assert_eq!(session.dispatch(1, envelope(1, "A")), None);
    assert_eq!(session.dispatch(3, envelope(3, "A")), Some(3));
    // Out of order, behind what was received, is refused.
    assert_eq!(session.dispatch(2, envelope(2, "A")), None);
}

#[test]
fn the_replay_buffer_is_bounded() {
    let (mut session, _) = alive();
    session.ready(None).unwrap();
    for sequence in 1..=10 {
        session.dispatch(sequence, envelope(sequence, "A"));
    }
    // Only the last four are kept, so a longer absence asks for an
    // identify rather than a resume that would lose events.
    assert_eq!(session.replay().len(), 4);
    assert_eq!(session.replay()[0].0, 7);

    session.applied(8);
    let replay = session.replay();
    assert_eq!(replay.len(), 2);
    assert_eq!(replay[0].0, 9);
}

#[test]
fn a_lost_line_and_an_asked_for_reconnect_resume() {
    let (mut session, _) = alive();
    session.ready(Some("s".to_owned())).unwrap();
    session.dispatch(1, envelope(1, "A"));
    session.applied(1);

    let transition = session.ended(Ending::Lost);
    assert!(matches!(transition, Transition::Reconnect { .. }));
    assert_eq!(session.state(), State::Reconnecting);
    assert!(session.state().is_resumable());

    let identify = Identify {
        token: String::new(),
        capabilities: 0,
        properties: Default::default(),
        compress: true,
    };
    match session.opening_command("token", &identify) {
        Command::Resume(resume) => {
            assert_eq!(resume.session_id, "s");
            assert_eq!(resume.sequence, Some(1));
            assert_eq!(resume.token, "token");
        }
        other => panic!("{other:?}"),
    }

    let transition = session.ended(Ending::ReconnectAsked);
    assert!(matches!(transition, Transition::Reconnect { .. }));
    assert_eq!(session.state(), State::Reconnecting);
}

#[test]
fn an_invalid_session_identifies_when_it_may_not_resume() {
    let (mut session, _) = alive();
    session.ready(Some("s".to_owned())).unwrap();
    session.dispatch(1, envelope(1, "A"));
    session.applied(1);

    // `d: true`: the session survives a resume.
    let transition = session.ended(Ending::InvalidSession { resumable: true });
    assert_eq!(transition, Transition::Resume);
    assert_eq!(session.session_id(), Some("s"));

    // `d: false`: it does not, and nothing may name it again.
    let transition = session.ended(Ending::InvalidSession { resumable: false });
    assert_eq!(transition, Transition::Identify);
    assert_eq!(session.state(), State::Identifying);
    assert_eq!(session.session_id(), None);
    assert!(session.replay().is_empty());
    let identify = Identify {
        token: String::new(),
        capabilities: 0,
        properties: Default::default(),
        compress: true,
    };
    assert!(matches!(
        session.opening_command("token", &identify),
        Command::Identify(_)
    ));
}

#[test]
fn a_refused_token_stops_and_says_why() {
    let (mut session, _) = alive();
    session.ready(None).unwrap();
    let transition = session.ended(Ending::AuthFailed("the session expired".to_owned()));
    assert_eq!(
        transition,
        Transition::Stop("the session expired".to_owned())
    );
    assert_eq!(session.state(), State::Ended);
    assert!(!transition.will_reconnect());
    assert!(!session.state().is_alive());

    let (mut session, _) = alive();
    assert!(matches!(
        session.ended(Ending::Protocol("a broken frame".to_owned())),
        Transition::Stop(_)
    ));
    assert_eq!(session.state(), State::Ended);

    let (mut session, _) = alive();
    assert!(matches!(session.ended(Ending::Closed), Transition::Stop(_)));
    assert_eq!(session.state(), State::Closed);
}

#[test]
fn the_backoff_grows_is_jittered_and_is_capped() {
    let bounds = super::super::Bounds {
        max_backoff_ms: 8_000,
        ..super::super::Bounds::default()
    };
    let first = super::super::backoff(0, 0.0, &bounds);
    assert_eq!(first, Duration::from_millis(500));
    let second = super::super::backoff(1, 0.0, &bounds);
    assert_eq!(second, Duration::from_millis(1_000));
    assert!(super::super::backoff(4, 1.0, &bounds) <= Duration::from_millis(8_000));
    assert_eq!(
        super::super::backoff(40, 1.0, &bounds),
        Duration::from_millis(8_000)
    );
    // Neither jitter end is zero, so a reconnect always waits something.
    assert!(super::super::backoff(0, 0.0, &bounds) >= Duration::from_millis(1));
}

#[test]
fn queued_commands_are_bounded() {
    let (mut session, _) = alive();
    session
        .queue(Command::Heartbeat { sequence: None })
        .expect("room for one");
    session
        .queue(Command::Heartbeat { sequence: None })
        .expect("room for two");
    assert_eq!(session.queued(), 2);
    assert!(
        session
            .queue(Command::Heartbeat { sequence: None })
            .is_err()
    );
    assert_eq!(
        session.next_queued(),
        Some(Command::Heartbeat { sequence: None })
    );
    assert_eq!(session.queued(), 1);
}

#[test]
fn ready_before_hello_is_a_protocol_error() {
    let mut session = Session::new(4, 2);
    assert!(session.ready(None).is_err());
    session.hello(1_000, 0.0, Instant::now()).unwrap();
    assert!(session.ready(None).is_ok());
    // Identifying again ends at Ready too.
    let mut session = Session::new(4, 2);
    session.hello(1_000, 0.0, Instant::now()).unwrap();
    session.ended(Ending::InvalidSession { resumable: false });
    assert!(session.ready(Some("new".to_owned())).is_ok());
    assert_eq!(session.session_id(), Some("new"));
}
