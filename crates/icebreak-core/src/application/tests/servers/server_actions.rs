//! Create Event and Report Server, from a server's menu.

use super::*;
use icebreak_model::{
    chat::{EventPlace, NewEvent},
    report::ReportMenu,
};

/// Create Events, View Channel and Connect, as Discord numbers them.
const CREATE_EVENTS: u64 = 1 << 44;
const SEE_AND_JOIN: u64 = 1 << 10 | 1 << 20;

fn allow(app: &mut Application, bits: u64) {
    change_server(app, |server| {
        let bits = SEE_AND_JOIN | bits;
        server.put_role(&serde_json::json!({
            "id": "10", "name": "@everyone", "position": 0, "permissions": bits.to_string(),
        }));
    });
}

fn open(app: &mut Application) {
    let asked = app.dispatch(Action::Place(PlaceAction::OpenNewEvent(
        "discord:10".into(),
    )));
    assert!(asked.is_empty());
}

fn event(start_ms: u64) -> NewEvent {
    NewEvent {
        name: "Game night".into(),
        description: String::new(),
        place: EventPlace::Channel {
            room: "discord:10:14".into(),
            stage: false,
        },
        start_ms,
        end_ms: None,
    }
}

#[test]
fn who_may_create_events_makes_one_from_the_servers_menu() {
    let mut app = discord_server();
    assert!(
        !app.header_choices("discord:10")
            .contains(&MenuChoice::CreateEvent)
    );
    open(&mut app);
    assert!(app.state.new_event.is_none(), "she may not");

    allow(&mut app, CREATE_EVENTS);
    assert!(
        app.header_choices("discord:10")
            .contains(&MenuChoice::CreateEvent)
    );
    open(&mut app);
    let dialog = app.state.new_event.as_ref().expect("the dialog");
    assert_eq!(
        dialog.channels,
        [("discord:10:14".to_owned(), "Lounge".to_owned(), false)]
    );

    let now = icebreak_text::clock::now_ms();
    let create = |app: &mut Application, start| {
        app.dispatch(Action::Place(PlaceAction::CreateEvent(Box::new(event(
            start,
        )))))
    };
    assert!(create(&mut app, now - 1).is_empty(), "it's over already");
    assert!(app.state.new_event.as_ref().unwrap().error.is_some());
    let sent = create(&mut app, now + 3_600_000);
    assert!(matches!(
        sent.as_slice(),
        [Effect::Backend(Command::Server(ServerCommand::CreateEvent { server, .. }))]
            if server == "discord:10"
    ));
    assert!(
        create(&mut app, now + 3_600_000).is_empty(),
        "it's sent once"
    );

    let answer = |app: &mut Application, result| {
        app.apply(Event::Server(ServerEvent::EventCreated {
            server: "discord:10".into(),
            result,
        }));
    };
    answer(&mut app, Err("No.".into()));
    let dialog = app.state.new_event.as_ref().expect("still open");
    assert_eq!(dialog.error.as_deref(), Some("No."));
    assert!(!create(&mut app, now + 3_600_000).is_empty());
    answer(&mut app, Ok(()));
    assert!(app.state.new_event.is_none());
}

#[test]
fn a_server_is_reported_through_its_own_menu() {
    let mut app = discord_server();
    let asked = app.dispatch(Action::Report(ReportAction::OpenServer(
        "discord:10".into(),
    )));
    let [Effect::Backend(Command::Room(RoomCommand::ReportMenu { request, room }))] =
        asked.as_slice()
    else {
        panic!("the menu wasn't asked for");
    };
    assert_eq!(room, "discord:10");
    let request = *request;
    let dialog = app.state.report.as_ref().expect("a dialog");
    assert!(dialog.about_server() && dialog.user.is_none());
    assert_eq!(dialog.author, "Test");

    let menu = ReportMenu::parse(&serde_json::json!({
        "name": "guild", "version": "1.0", "variant": "3", "root_node_id": 1,
        "nodes": {"1": {"header": "Report", "button": {"type": "submit"}}},
    }))
    .unwrap();
    app.apply(Event::Room(RoomEvent::ReportMenu {
        request,
        result: Ok(Arc::new(menu)),
    }));
    let sent = app.dispatch(Action::Report(ReportAction::Press));
    assert!(matches!(
        sent.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Report { room, report, .. }))]
            if room == "discord:10" && report.name == "guild" && report.item.is_empty()
    ));
}
