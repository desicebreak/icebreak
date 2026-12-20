use icebreak_core::application::NewThread;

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
