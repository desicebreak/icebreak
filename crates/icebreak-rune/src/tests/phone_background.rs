//! A phone out of sight: when it keeps its connection, what a hidden
//! window's notifications ask of the system, and a tapped one's conversation
//! (docs/client/background.md).

use std::sync::{Arc, Mutex, atomic::Ordering};

use icebreak_model::network::Network;
use icebreak_protocol::{
    chat::Alert,
    desktop::{
        Desktop,
        background::{Background, Notice},
    },
};

use super::preview;
use crate::{
    background::WindowBackground,
    desktop::{Around, WindowDesktop},
};

/// A phone that records what it was last told about its connection.
#[derive(Clone, Default)]
struct Phone(Arc<Mutex<Vec<bool>>>);

impl Phone {
    fn told(&self) -> Vec<bool> {
        self.0.lock().unwrap().clone()
    }
}

impl Desktop for Phone {
    fn background(&self) -> Option<Arc<dyn Background>> {
        Some(Arc::new(self.clone()))
    }
}

impl Background for Phone {
    fn can_keep(&self) -> bool {
        true
    }

    fn keep(&self, notice: Option<&Notice>) {
        self.0.lock().unwrap().push(notice.is_some());
    }

    fn badge(&self, _unread: u32) {}

    fn pump(&self) {}
}

fn alert(room: &str) -> Alert {
    Alert {
        room: room.to_owned(),
        title: "Riley".into(),
        body: "hello".into(),
        picture: None,
        call: false,
        mention: false,
        quiet: false,
        volume: None,
        plugin: None,
    }
}

#[test]
fn the_connection_is_asked_for_and_let_go_as_the_switch_and_the_window_say() {
    let mut runtime = preview();
    let phone = Phone::default();
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    runtime.state.start_background();
    // Fluxer notifies nothing, so its account alone keeps nothing.
    let fluxer = runtime
        .state
        .client
        .app
        .state
        .account_on_mut(Network::Fluxer);
    fluxer.signed_in = Some("riley".into());
    runtime.state.sync_background();
    runtime.state.client.app.state.discord_mut().linked = true;
    runtime.state.sync_background();
    runtime.state.sync_background();
    assert_eq!(phone.told(), [false, true], "told once, not on every run");

    runtime.update(|window, tx| window.on_focus(false, tx));
    assert!(runtime.state.around.phone.hidden.load(Ordering::Acquire));
    // A start the system refused is asked for again in front.
    runtime.update(|window, tx| window.on_focus(true, tx));
    assert!(!runtime.state.around.phone.hidden.load(Ordering::Acquire));
    assert_eq!(phone.told(), [false, true, true]);

    runtime.state.prefs.background_connection = false;
    runtime.state.sync_background();
    assert_eq!(phone.told(), [false, true, true, false]);
}

#[test]
fn a_message_sound_turned_down_to_nothing_makes_the_notification_quiet() {
    let mut runtime = preview();
    runtime.state.around = Around::for_tests(Arc::new(Phone::default()));
    runtime.state.start_background();
    let mut heard = alert("room");
    runtime.state.phone_alert(&mut heard);
    assert!(!heard.quiet);
    runtime.state.prefs.sounds.sound_volume = Some(0);
    let mut silent = alert("room");
    runtime.state.phone_alert(&mut silent);
    assert!(silent.quiet);
}

#[test]
fn a_tapped_notification_leaves_settings_for_its_conversation() {
    let mut runtime = preview();
    let state = runtime.state.client.state();
    let other = state
        .rooms
        .iter()
        .find(|room| !room.voice && Some(&room.id) != state.selected.as_ref())
        .expect("another text room")
        .id
        .clone();
    runtime.state.settings.open = true;
    runtime.state.open_notified(other.clone());
    assert_eq!(runtime.state.client.state().selected, Some(other));
    assert!(!runtime.state.settings.open);
    assert!(runtime.state.around.phone.opening.is_none());
}

#[test]
fn only_discord_is_asked_for_a_conversation_no_list_has_yet() {
    let mut runtime = preview();
    runtime.state.client.app.state.discord_mut().online = true;
    // Matrix may still be signing in as Discord is already online.
    let room = "!later:example.org";
    runtime.state.open_notified(room.to_owned());
    assert!(runtime.state.around.phone.opening.is_some());
    let mut listed = (*runtime.state.client.state().rooms[0]).clone();
    listed.id = room.to_owned();
    runtime.state.client.app.state.rooms.push(Arc::new(listed));
    runtime.state.open_waiting();
    assert!(runtime.state.around.phone.opening.is_none());
    // A thread of Discord's needs no list.
    runtime.state.open_notified("discord:1".to_owned());
    assert!(runtime.state.around.phone.opening.is_none());
}
