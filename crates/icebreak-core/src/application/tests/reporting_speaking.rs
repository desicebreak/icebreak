//! Report Message's walk through Discord's menu, and Speak Message: what
//! each sends, and what stops it.

use std::sync::Arc;

use super::*;
use icebreak_app_conversation::traits::SpeechActions;
use icebreak_app_state::{ReportSending, ReportStage};
use icebreak_audio::speech::SpeechError;
use icebreak_model::report::ReportMenu;
use serde_json::json;

const DM: &str = "discord:7";

/// Discord beside Matrix, with a DM holding Bob's message and one's own.
fn app() -> Application {
    let mut app = connected();
    app.apply(
        ViewBuilder::new(Network::Discord)
            .rooms([preview_room(DM, "Discord DM", true, 2)])
            .event(),
    );
    app.dispatch(Action::Open(DM.into()));
    let mut theirs = message("d:100", false);
    theirs.body = "**Buy** ||now|| :blob:".into();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: DM.into(),
        messages: timeline(vec![theirs, message("d:101", true)]),
    }));
    app
}

fn menu() -> Arc<ReportMenu> {
    let next = |target| json!({"type": "next", "target": target});
    Arc::new(
        ReportMenu::parse(&json!({
            "name": "message", "version": "1.0", "variant": "6",
            "root_node_id": 1, "success_node_id": 8, "fail_node_id": 9,
            "nodes": {
                "1": {"header": "Report", "children": [["Spam", 2], ["Danger", 6], ["Round", 4]]},
                "2": {"header": "What kind?", "button": next(3), "is_multi_select_required": true,
                      "elements": [{"name": "kind", "type": "checkbox", "should_submit_data": true,
                                    "data": [["ads", "Ads"], ["scam", "Scam"]]}]},
                "3": {"header": "Summary", "button": {"type": "submit"}},
                "4": {"header": "Round", "button": next(1)},
                "6": {"header": "Sending", "is_auto_submit": true, "button": {"type": "submit"}},
                "8": {"header": "Thanks", "button": {"type": "done"}},
                "9": {"header": "Wrong", "button": {"type": "done"}},
            }
        }))
        .expect("a menu"),
    )
}

/// The request id of the one report command among `effects`.
fn asked(effects: &[Effect]) -> u64 {
    match effects {
        [Effect::Backend(Command::Room(RoomCommand::ReportMenu { request, room }))] => {
            assert_eq!(room, DM);
            *request
        }
        _ => panic!("expected the menu to be asked for"),
    }
}

fn answer(app: &mut Application, request: u64, result: Result<Arc<ReportMenu>, String>) {
    app.apply(Event::Room(RoomEvent::ReportMenu { request, result }));
}

fn sent(app: &mut Application, request: u64, result: Result<(), String>) {
    app.apply(Event::Room(RoomEvent::Reported { request, result }));
}

fn report(app: &mut Application, action: ReportAction) -> Vec<Effect> {
    app.dispatch(Action::Report(action))
}

fn sending(app: &Application) -> &ReportSending {
    match &app.state.report.as_ref().expect("a report").stage {
        ReportStage::Walking(flow) => &flow.sending,
        _ => panic!("the menu isn't walked"),
    }
}

fn header(app: &Application) -> &str {
    match &app.state.report.as_ref().expect("a report").stage {
        ReportStage::Walking(flow) => flow.page().map_or("", |page| &page.header),
        _ => panic!("the menu isn't walked"),
    }
}

#[test]
fn a_report_goes_only_when_submitted_and_only_once() {
    let mut app = app();
    // One's own message isn't offered a report.
    assert!(report(&mut app, ReportAction::Open("d:101".into())).is_empty());
    assert!(app.state.report.is_none());

    let request = asked(&report(&mut app, ReportAction::Open("d:100".into())));
    let dialog = app.state.report.as_ref().expect("a dialog");
    assert_eq!(
        dialog.excerpt.matches("now").count(),
        0,
        "a spoiler stays hidden"
    );
    answer(&mut app, request + 1, Ok(menu()));
    assert!(matches!(
        app.state.report.as_ref().unwrap().stage,
        ReportStage::Loading
    ));
    answer(&mut app, request, Ok(menu()));
    assert_eq!(header(&app), "Report");

    assert!(report(&mut app, ReportAction::Choose(0)).is_empty());
    // Nothing is ticked yet, so Next waits.
    assert!(report(&mut app, ReportAction::Press).is_empty());
    assert_eq!(header(&app), "What kind?");
    let tick = ReportAction::Toggle {
        element: "kind".into(),
        value: "scam".into(),
    };
    assert!(report(&mut app, tick).is_empty());
    assert!(report(&mut app, ReportAction::Press).is_empty());
    assert_eq!(header(&app), "Summary");
    // Back and forth keeps the answer.
    report(&mut app, ReportAction::Back);
    assert!(report(&mut app, ReportAction::Press).is_empty());

    let effects = report(&mut app, ReportAction::Press);
    let [Effect::Backend(Command::Room(RoomCommand::Report { report: body, .. }))] =
        effects.as_slice()
    else {
        panic!("expected the report");
    };
    assert_eq!(body.item, "d:100");
    assert_eq!(body.breadcrumbs, [1, 2, 3]);
    assert_eq!(body.elements["kind"], ["scam"]);
    assert!(
        report(&mut app, ReportAction::Press).is_empty(),
        "sent twice"
    );
    assert!(report(&mut app, ReportAction::Retry).is_empty());

    sent(&mut app, request, Err("Try later.".into()));
    assert_eq!(*sending(&app), ReportSending::Failed("Try later.".into()));
    assert_eq!(header(&app), "Wrong");
    let again = report(&mut app, ReportAction::Retry);
    assert!(matches!(
        again.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Report { .. }))]
    ));
    sent(&mut app, request, Ok(()));
    assert_eq!(header(&app), "Thanks");
    report(&mut app, ReportAction::Press);
    assert!(app.state.report.is_none());
}

#[test]
fn a_report_menu_that_fails_or_loops_says_so() {
    let mut app = app();
    let first = asked(&report(&mut app, ReportAction::Open("d:100".into())));
    answer(&mut app, first, Err("No menu.".into()));
    assert!(matches!(
        &app.state.report.as_ref().unwrap().stage,
        ReportStage::Failed(reason) if reason == "No menu."
    ));
    let second = asked(&report(&mut app, ReportAction::Retry));
    assert_ne!(first, second);
    answer(&mut app, first, Ok(menu()));
    assert!(matches!(
        app.state.report.as_ref().unwrap().stage,
        ReportStage::Loading
    ));
    answer(&mut app, second, Ok(menu()));
    // A page that leads back to one already walked goes nowhere.
    report(&mut app, ReportAction::Choose(2));
    assert!(report(&mut app, ReportAction::Press).is_empty());
    assert_eq!(header(&app), "Round");
    let ReportStage::Walking(flow) = &app.state.report.as_ref().unwrap().stage else {
        panic!("the menu isn't walked");
    };
    assert!(flow.error.is_some());
    // A page that submits by itself does, when it's reached.
    report(&mut app, ReportAction::Back);
    assert!(matches!(
        report(&mut app, ReportAction::Choose(1)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Report { .. }))]
    ));
    report(&mut app, ReportAction::Close);
    assert!(app.state.report.is_none());
}

fn speak(app: &mut Application, item: &str) -> Vec<Effect> {
    app.dispatch(Action::Speech(SpeechAction::Speak(item.into())))
}

fn spoken(effects: &[Effect]) -> (u64, &str) {
    match effects {
        [Effect::Speak { id, text }] => (*id, text),
        _ => panic!("expected speech"),
    }
}

#[test]
fn speaking_reads_the_words_one_message_at_a_time() {
    let mut app = app();
    let first_effects = speak(&mut app, "d:100");
    let (first, text) = spoken(&first_effects);
    assert!(text.starts_with("Buy "), "{text:?}");
    assert!(!text.contains('*') && !text.contains("now"), "{text:?}");
    let (second, text) = {
        let effects = speak(&mut app, "d:101");
        let (id, text) = spoken(&effects);
        (id, text.to_owned())
    };
    assert_eq!(text, "Body of d:101");
    assert_ne!(first, second);
    // The one it replaced ending says nothing of the one now read.
    app.speech_ended(first, Ok(()));
    assert_eq!(app.state.speaking.as_ref().unwrap().item, "d:101");
    app.speech_ended(second, Err(SpeechError::Failed));
    assert!(app.state.speaking.is_none());
    assert!(
        app.state
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("speech"))
    );

    speak(&mut app, "d:100");
    let stop = app.dispatch(Action::Speech(SpeechAction::Stop));
    assert!(matches!(stop.as_slice(), [Effect::StopSpeaking]));
    assert!(app.dispatch(Action::Speech(SpeechAction::Stop)).is_empty());
}

#[test]
fn signing_out_stops_the_speech_and_drops_the_report() {
    let mut app = app();
    speak(&mut app, "d:100");
    report(&mut app, ReportAction::Open("d:100".into()));
    let effects = app.apply(Event::Account(Network::Discord, AccountEvent::LoggedOut));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::StopSpeaking))
    );
    assert!(app.state.speaking.is_none() && app.state.report.is_none());

    // Signing out of the last account too, which starts over.
    let mut app = new_application();
    app.dispatch(Action::Preview);
    let item = app.state.messages[1].item.clone();
    speak(&mut app, &item);
    let network = app.state.primary().network;
    let effects = app.apply(Event::Account(network, AccountEvent::LoggedOut));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::StopSpeaking))
    );
}
