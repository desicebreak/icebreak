//! A joined call on a phone (390×844): the stage in one column, controls a
//! finger can hit, menus as bottom sheets, no window of their own, and the
//! bar that leads back to the call from other pages.

use std::sync::{Arc, Mutex};

use icebreak_app_state::Action;
use icebreak_model::voice::{Participant, Phase};
use icebreak_protocol::desktop::{
    Desktop,
    calls::{Ask, Call, Calls, Route, RouteKind, Routes},
};
use icebreak_rune_kit::window_mobile::Pane;
use rune::Runtime;

use super::{
    mobile_nav::{back, phone},
    press,
};
use crate::{desktop::Around, window::Window};

const WIDE: f32 = 390.0;
const HIGH: f32 = 844.0;
const TAP: f32 = 44.0;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..20 {
        runtime.frame(1.0 / 60.0);
    }
    super::at_rest(runtime);
}

fn rect(runtime: &Runtime<Window>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(key))
        .map(|e| e.rect)
}

/// `key` is in the window, and a finger can hit it.
fn tappable(runtime: &Runtime<Window>, key: &str) {
    let [x, y, w, h] = rect(runtime, key).unwrap_or_else(|| panic!("no element {key}"));
    assert!(w >= TAP - 0.5 && h >= TAP - 0.5, "{key} is {w}×{h}");
    assert!(
        x >= -0.5 && y >= -0.5 && x + w <= WIDE + 0.5 && y + h <= HIGH + 0.5,
        "{key} is at {x},{y} {w}×{h}"
    );
}

/// The preview's phone in a Discord voice channel's call, with `others`
/// streaming beside this account. Returns the runtime and the channel.
fn in_call(others: &[&str]) -> (Runtime<Window>, String) {
    let mut runtime = phone();
    let room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_mut().online = true;
        let room = state
            .rooms
            .iter_mut()
            .find(|r| r.voice)
            .expect("preview has a voice channel");
        Arc::make_mut(room).network = icebreak_model::network::Network::Discord;
        room.id.clone()
    };
    runtime.state.dispatch(Action::Open(room.clone()));
    settle(&mut runtime);
    press(&mut runtime, "stage/join");
    let voice = &mut runtime.state.client.app.state.voice;
    assert_eq!(voice.phase, Phase::Connected, "the preview joins at once");
    for (index, name) in others.iter().enumerate() {
        voice.participants.push(Participant {
            id: format!("u{index}"),
            user: (*name).into(),
            person: format!("u{index}"),
            local: false,
            muted: false,
            deafened: false,
            server_muted: false,
            speaking_blocked: false,
            server_deafened: false,
            speaking: false,
            connected: true,
            problem: None,
            streaming: true,
            video: None,
            avatar: None,
        });
    }
    settle(&mut runtime);
    (runtime, room)
}

#[test]
fn the_call_is_one_column_with_controls_a_finger_can_hit() {
    let (runtime, _) = in_call(&["Alice", "Bob"]);
    let status = rect(&runtime, "stage/status").expect("the call's status");
    let stage = rect(&runtime, "voice/media").expect("the tiles");
    assert!(status[1] + status[3] <= stage[1] + 0.5, "status on top");
    for key in [
        "stage/mute",
        "stage/deafen",
        "stage/camera",
        "stage/more",
        "stage/leave",
    ] {
        tappable(&runtime, key);
        let button = rect(&runtime, key).unwrap();
        assert!(button[1] >= stage[1] + stage[3] - 0.5, "{key} is below");
    }
    assert!(
        runtime.find("stage/share").is_none(),
        "the preview shares no screen"
    );
    tappable(&runtime, "voice/watch/u0");
}

#[test]
fn a_menu_is_a_sheet_from_the_bottom() {
    let (mut runtime, _) = in_call(&[]);
    press(&mut runtime, "stage/more");
    settle(&mut runtime);
    let card = rect(&runtime, "call/popup/card").expect("a sheet");
    assert_eq!((card[0], card[2]), (0.0, WIDE));
    assert!((card[1] + card[3] - HIGH).abs() < 0.5, "at the bottom");
    tappable(&runtime, "call/own-camera");
    back(&mut runtime);
    assert!(runtime.find("call/popup").is_none(), "Back closes it");
    assert!(runtime.find("stage/leave").is_some(), "the call stays");
}

#[test]
fn a_phone_pops_no_tile_out() {
    let (mut runtime, _) = in_call(&["Alice"]);
    press(&mut runtime, "voice/video/u0");
    settle(&mut runtime);
    let elements = runtime.elements();
    let out: Vec<_> = elements
        .iter()
        .filter_map(|e| e.key.as_deref())
        .filter(|key| key.starts_with("stage/pop-out"))
        .collect();
    assert!(out.is_empty(), "{out:?}");
}

#[test]
fn the_bar_shows_the_call_on_other_pages_and_returns_to_it() {
    let (mut runtime, room) = in_call(&[]);
    assert!(runtime.find("call/bar").is_none(), "the call shows itself");

    let other = runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| !r.voice)
        .expect("a text channel")
        .id
        .clone();
    runtime.state.dispatch(Action::Open(other));
    settle(&mut runtime);
    tappable(&runtime, "call/bar");
    let bar = rect(&runtime, "call/bar").unwrap();
    let composer = rect(&runtime, "composer").expect("the composer");
    assert!(bar[1] + bar[3] <= composer[1], "over the page, not on it");
    assert!(composer[1] + composer[3] <= HIGH + 0.5, "the page fits");

    press(&mut runtime, "call/bar");
    settle(&mut runtime);
    assert_eq!(runtime.state.client.state().selected, Some(room));
    assert!(runtime.find("call/bar").is_none());
    tappable(&runtime, "stage/leave");

    // Home has the account's dock instead.
    back(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    assert!(runtime.find("call/bar").is_none());
    assert!(runtime.find("voice/dock-room").is_some());
}

#[test]
fn a_tap_on_a_voice_channel_joins_it_on_its_own_page() {
    let (mut runtime, room) = in_call(&[]);
    press(&mut runtime, "stage/leave");
    runtime.state.dispatch(Action::Open(room.clone()));
    back(&mut runtime);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);

    press(&mut runtime, &room);
    settle(&mut runtime);
    assert_eq!(runtime.state.client.state().selected, Some(room));
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
    tappable(&runtime, "stage/leave");
}

#[test]
fn the_calls_buttons_share_one_row() {
    let (mut runtime, _) = in_call(&[]);
    let state = &mut runtime.state.client.app.state;
    state.voice.can_film = true;
    state.voice.soundboard = Some([].into());
    settle(&mut runtime);
    let mute = rect(&runtime, "stage/mute").unwrap();
    for key in ["stage/camera", "stage/soundboard", "stage/leave"] {
        tappable(&runtime, key);
        assert_eq!(rect(&runtime, key).unwrap()[1], mute[1], "{key}");
    }
}

#[test]
fn the_bar_goes_with_the_call() {
    let (mut runtime, _) = in_call(&[]);
    let other = runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|r| !r.voice)
        .expect("a text channel")
        .id
        .clone();
    runtime.state.dispatch(Action::Open(other));
    settle(&mut runtime);
    assert!(runtime.find("call/bar").is_some());
    runtime
        .state
        .dispatch(Action::Voice(icebreak_model::voice::Command::Leave));
    settle(&mut runtime);
    assert!(runtime.find("call/bar").is_none());
}

/// A phone that runs the call's audio, with the notifications and the
/// microphone refused.
#[derive(Clone, Default)]
struct Phone(Arc<Mutex<Option<i32>>>);

impl Desktop for Phone {
    fn microphone_allowed(&self) -> bool {
        false
    }

    fn calls(&self) -> Option<Arc<dyn Calls>> {
        Some(Arc::new(self.clone()))
    }
}

impl Calls for Phone {
    fn changed(&self, _call: Option<&Call>, _ask: &Ask) {}

    fn routes(&self) -> Routes {
        let route = |id, kind, name: &str| Route {
            id,
            kind,
            name: name.into(),
        };
        Routes {
            current: self.0.lock().unwrap().or(Some(2)),
            all: vec![
                route(1, RouteKind::Earpiece, "Pixel"),
                route(2, RouteKind::Speaker, "Pixel"),
                route(3, RouteKind::Bluetooth, "Buds"),
            ],
        }
    }

    fn choose_route(&self, id: i32) {
        *self.0.lock().unwrap() = Some(id);
    }

    fn notification_allowed(&self) -> bool {
        false
    }
}

fn says(runtime: &Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|e| e.text.as_deref().is_some_and(|text| text.contains(words)))
}

#[test]
fn the_sound_goes_where_it_is_chosen_to() {
    let (mut runtime, _) = in_call(&[]);
    assert!(
        runtime.find("stage/route").is_none(),
        "no route to choose without the system's"
    );
    let phone = Phone::default();
    runtime.state.around = Around::for_tests(Arc::new(phone.clone()));
    settle(&mut runtime);
    tappable(&runtime, "stage/route");
    press(&mut runtime, "stage/route");
    settle(&mut runtime);
    tappable(&runtime, "call/route/1");
    assert!(says(&runtime, "Buds"), "the headset is named");
    press(&mut runtime, "call/route/3");
    settle(&mut runtime);
    assert_eq!(*phone.0.lock().unwrap(), Some(3));
    assert!(runtime.find("call/popup").is_none(), "the sheet closes");
}

#[test]
fn a_refused_permission_says_what_it_costs() {
    let (mut runtime, _) = in_call(&[]);
    assert!(!says(&runtime, "microphone"));
    runtime.state.around = Around::for_tests(Arc::new(Phone::default()));
    settle(&mut runtime);
    assert!(says(&runtime, "others can't hear you"));
    assert!(says(&runtime, "no mute or leave button"));
    // The controls still fit under the words.
    tappable(&runtime, "stage/leave");
}

#[test]
fn nothing_on_the_call_runs_past_the_window() {
    let (runtime, _) = in_call(&["Alice"]);
    let past: Vec<String> = runtime
        .elements()
        .iter()
        .filter(|e| !e.exiting && (e.key.is_some() || e.text.is_some()))
        .filter(|e| {
            let [x, _, w, h] = e.rect;
            w > 0.0 && h > 0.0 && (x < -0.5 || x + w > WIDE + 0.5)
        })
        .map(|e| format!("{:?} {:?} {:?}", e.key, e.text, e.rect))
        .collect();
    assert!(past.is_empty(), "{past:#?}");
}
