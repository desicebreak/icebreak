//! The microphone's permission, asked before a call is joined on a phone,
//! with a fake desktop that grants nothing until it's answered.

use crate::desktop::WindowDesktop;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use icebreak_app_state::Action;
use icebreak_protocol::desktop::{Desktop, Heard};

use super::preview;
use crate::desktop::Around;

#[derive(Default)]
pub(super) struct Inner {
    pub(super) allowed: AtomicBool,
    pub(super) asked: AtomicU32,
}

#[derive(Clone, Default)]
pub(super) struct Phone(Arc<Inner>);

impl std::ops::Deref for Phone {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

impl Desktop for Phone {
    fn microphone_allowed(&self) -> bool {
        self.allowed.load(Ordering::Relaxed)
    }

    fn ask_microphone(&self) {
        self.asked.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn a_call_waits_for_the_microphone_prompt_and_then_goes_ahead() {
    let mut runtime = preview();
    let room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let room = state.rooms.iter_mut().find(|r| r.voice).unwrap();
        Arc::make_mut(room).network = icebreak_model::network::Network::Discord;
        room.id.clone()
    };
    let phone = Phone::default();
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));

    runtime
        .state
        .dispatch(Action::RequestJoinVoice(room.clone()));
    assert_eq!(phone.asked.load(Ordering::Relaxed), 1, "the prompt shows");
    assert!(
        !runtime.state.client.state().voice.active(),
        "the call waits for the answer"
    );

    // Tapping again meanwhile doesn't stack a second prompt.
    runtime.state.dispatch(Action::RequestJoinVoice(room));
    assert_eq!(phone.asked.load(Ordering::Relaxed), 1);

    // Denied, it goes ahead all the same: the call says the microphone
    // couldn't be opened, as it does with the permission off in Settings.
    runtime.state.heard(Heard::Microphone(false));
    assert!(runtime.state.client.state().voice.active());
}

#[test]
fn what_needs_no_microphone_does_not_wait() {
    let mut runtime = preview();
    let phone = Phone::default();
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    runtime.state.dispatch(Action::Preview);
    assert_eq!(phone.asked.load(Ordering::Relaxed), 0);
}

#[test]
fn clicking_a_voice_channel_asks_before_it_joins() {
    let mut runtime = preview();
    let room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let room = state.rooms.iter_mut().find(|r| r.voice).unwrap();
        Arc::make_mut(room).network = icebreak_model::network::Network::Discord;
        room.id.clone()
    };
    let phone = Phone::default();
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    runtime.state.dispatch(Action::SelectRoom(room));
    assert_eq!(phone.asked.load(Ordering::Relaxed), 1);
    assert!(!runtime.state.client.state().voice.active());
    runtime.state.heard(Heard::Microphone(true));
    assert!(runtime.state.client.state().voice.active());
}
