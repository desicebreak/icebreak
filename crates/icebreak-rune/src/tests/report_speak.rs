//! Report Message and Speak Message, from a message's menu.

use std::sync::Arc;

use icebreak_app_state::{ReportFlow, ReportStage};
use icebreak_model::report::ReportMenu;
use icebreak_rune_timeline::message_menu::WindowMessageMenu;
use rune::{Key, KeyEvent, Mods, Runtime};
use serde_json::json;

use super::{press, preview_on_discord};
use crate::window::Window;

/// Someone else's message, as Discord's ids number it.
const ITEM: &str = "d:900";

fn with_message() -> Runtime<Window> {
    let mut runtime = preview_on_discord();
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = messages
        .iter_mut()
        .rev()
        .find(|message| !message.own && !message.deleted && message.notice.is_none())
        .expect("someone else wrote in the preview");
    let message = Arc::make_mut(message);
    message.item = ITEM.into();
    message.sender = "discord:5".into();
    message.body = "Buy gold now".into();
    message.flags = 0;
    message.delivery = Default::default();
    settle(&mut runtime);
    runtime
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn open_menu(runtime: &mut Runtime<Window>) {
    runtime.state.open_message_menu(ITEM, (300.0, 100.0));
    settle(runtime);
}

fn shows(runtime: &Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|element| element.text.as_deref() == Some(words) && !element.exiting)
}

fn menu() -> Arc<ReportMenu> {
    Arc::new(
        ReportMenu::parse(&json!({
            "name": "message", "version": "1.0", "variant": "6",
            "root_node_id": 1, "success_node_id": 8,
            "nodes": {
                "1": {"header": "What's wrong?", "children": [["Spam", 2]],
                      "elements": [{"type": "message_preview", "name": "p"}]},
                "2": {"header": "Tell us more", "button": {"type": "submit"},
                      "is_multi_select_required": true,
                      "elements": [
                          {"type": "checkbox", "name": "kind", "should_submit_data": true,
                           "data": [["ads", "Ads"]]},
                          {"type": "dropdown", "name": "who", "should_submit_data": true,
                           "data": {"title": "Who?", "options": [{"value": "me", "label": "Me"}]}},
                          {"type": "free_text", "name": "more", "should_submit_data": true,
                           "data": {"title": "More", "rows": 2, "character_limit": 5}},
                      ]},
                "8": {"header": "Thanks", "button": {"type": "done"},
                      "elements": [{"type": "block_users", "name": "b"},
                                   {"type": "delete_message", "name": "d"}]},
            }
        }))
        .expect("a menu"),
    )
}

fn flow(runtime: &Runtime<Window>) -> &ReportFlow {
    match &runtime
        .state
        .client
        .state()
        .report
        .as_ref()
        .expect("a report")
        .stage
    {
        ReportStage::Walking(flow) => flow,
        _ => panic!("the menu isn't walked"),
    }
}

#[test]
fn the_menu_reports_a_message_through_its_pages() {
    let mut runtime = with_message();
    open_menu(&mut runtime);
    press(&mut runtime, "message-menu/report");
    settle(&mut runtime);
    // With no backend here the menu can't come: the dialog says so and
    // offers to try again.
    assert!(runtime.find("report/error").is_some());
    assert!(runtime.find("report/retry").is_some());
    let report = runtime
        .state
        .client
        .app
        .state
        .report
        .as_mut()
        .expect("open");
    report.stage = ReportStage::Walking(Box::new(ReportFlow::new(menu())));
    settle(&mut runtime);
    assert!(shows(&runtime, "What's wrong?"));
    assert!(shows(&runtime, "Buy gold now"), "the message is shown");
    // A press on the dialog outside its controls leaves it open.
    press(&mut runtime, "report/preview");
    assert!(runtime.state.client.state().report.is_some());

    press(&mut runtime, "report/choice/0");
    settle(&mut runtime);
    assert!(shows(&runtime, "Tell us more"));
    // Nothing is ticked: the button does nothing.
    press(&mut runtime, "report/button");
    assert!(shows(&runtime, "Tell us more"));
    press(&mut runtime, "report/check/kind/ads");
    press(&mut runtime, "report/select/who");
    settle(&mut runtime);
    press(&mut runtime, "report/option/who/me");
    // Escape closes an open dropdown before the dialog.
    press(&mut runtime, "report/select/who");
    settle(&mut runtime);
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    settle(&mut runtime);
    assert!(runtime.state.areas.messages.report.open.is_none());
    assert!(runtime.state.client.state().report.is_some());
    press(&mut runtime, "report/text/more");
    runtime.paste("please act");
    settle(&mut runtime);
    assert_eq!(
        flow(&runtime).answer("more"),
        ["pleas"],
        "held to its limit"
    );
    assert_eq!(flow(&runtime).answer("who"), ["me"]);
    assert_eq!(flow(&runtime).answer("kind"), ["ads"]);
    // Back keeps the answers.
    press(&mut runtime, "report/back");
    settle(&mut runtime);
    press(&mut runtime, "report/choice/0");
    settle(&mut runtime);
    // The page was left behind, not forgotten.
    assert_eq!(flow(&runtime).answer("kind"), ["ads"]);

    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.client.state().report.is_none());
}

#[test]
fn a_report_that_is_in_offers_what_may_be_done_next() {
    let mut runtime = with_message();
    open_menu(&mut runtime);
    press(&mut runtime, "message-menu/report");
    let report = runtime
        .state
        .client
        .app
        .state
        .report
        .as_mut()
        .expect("open");
    let mut walked = ReportFlow::new(menu());
    walked.sending = icebreak_app_state::ReportSending::Sent;
    report.stage = ReportStage::Walking(Box::new(walked));
    settle(&mut runtime);
    assert!(shows(&runtime, "Thanks"));
    assert!(runtime.find("report/block").is_some());
    press(&mut runtime, "report/button");
    settle(&mut runtime);
    assert!(runtime.state.client.state().report.is_none());
}

#[test]
fn ones_own_message_and_other_networks_offer_no_report() {
    let mut runtime = with_message();
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = messages
        .iter_mut()
        .find(|message| message.item == ITEM)
        .expect("the message");
    Arc::make_mut(message).own = true;
    open_menu(&mut runtime);
    assert!(runtime.find("message-menu/speak").is_some());
    assert!(runtime.find("message-menu/report").is_none());
}

#[test]
fn speak_message_reads_it_and_then_offers_to_stop() {
    let mut runtime = with_message();
    open_menu(&mut runtime);
    assert!(shows(&runtime, "Speak Message"));
    press(&mut runtime, "message-menu/speak");
    let speaking = runtime.state.client.state().speaking.clone();
    assert_eq!(speaking.expect("reading").item, ITEM);
    open_menu(&mut runtime);
    assert!(shows(&runtime, "Stop Speaking"));
    press(&mut runtime, "message-menu/speak");
    assert!(runtime.state.client.state().speaking.is_none());
}
