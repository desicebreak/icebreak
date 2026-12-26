use icebreak_app_state::NewThread;

use super::settle;
use crate::tests::{press, preview};

/// The form as the core would open it, which needs a Discord channel the
/// preview doesn't have.
fn open_form(runtime: &mut rune::Runtime<crate::window::Window>) {
    let state = &mut runtime.state.client.app.state;
    let room = state.selected.clone().expect("a room");
    let form = NewThread {
        room,
        can_private: true,
        ..NewThread::default()
    };
    state.new_thread = Some(form);
    settle(runtime);
}

#[test]
fn new_thread_form_shows_its_fields_and_the_private_switch() {
    let mut runtime = preview();
    open_form(&mut runtime);
    assert!(runtime.find("new-thread/panel").is_some());
    assert!(runtime.find("new-thread/name").is_some());
    assert!(runtime.find("new-thread/body").is_some());
    assert!(runtime.find("new-thread/private").is_some());
    assert!(runtime.find("new-thread/leaving").is_none());
}

#[test]
fn new_thread_leave_question_appears_over_the_form() {
    let mut runtime = preview();
    open_form(&mut runtime);
    if let Some(form) = runtime.state.client.app.state.new_thread.as_mut() {
        form.leaving = true;
    }
    settle(&mut runtime);
    assert!(runtime.find("new-thread/leaving").is_some());
    press(&mut runtime, "new-thread/stay");
    assert!(
        runtime
            .state
            .client
            .state()
            .new_thread()
            .is_some_and(|form| !form.leaving)
    );
}

#[test]
fn closing_a_panel_leaves_the_search_box_alone() {
    let mut runtime = preview();
    open_form(&mut runtime);
    press(&mut runtime, "new-thread/close");
    settle(&mut runtime);
    assert!(runtime.find("new-thread/panel").is_none());
    assert!(runtime.find("search/popout").is_none());
    assert!(!runtime.state.search_input.focused);
}

#[test]
fn replying_in_the_thread_beside_writes_in_the_thread() {
    use icebreak_model::chat::ChatMessage;
    use std::sync::Arc;
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let mut thread = state.rooms[0].as_ref().clone();
    thread.id = "discord:10:900".into();
    thread.parent = state.selected.clone();
    state.rooms.push(Arc::new(thread));
    state.aside = Some(icebreak_app_state::state::aside::Aside {
        room: "discord:10:900".into(),
        ready: true,
        history_start: true,
        messages: Arc::new(vec![Arc::new(ChatMessage {
            item: "d:901".into(),
            author: "Maya".into(),
            body: "In the thread".into(),
            can_reply: true,
            ..ChatMessage::default()
        })]),
        ..Default::default()
    });
    settle(&mut runtime);
    let (x, y) = runtime.find("d:901").expect("the thread's message");
    runtime.secondary_down(x, y);
    runtime.secondary_up(x, y);
    settle(&mut runtime);
    press(&mut runtime, "message-menu/reply");
    settle(&mut runtime);
    assert!(runtime.state.threads_ui.aside_composer.focused);
    assert!(!runtime.state.composer.focused);
}
