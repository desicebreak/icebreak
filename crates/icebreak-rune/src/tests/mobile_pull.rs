//! A message pulled to the left under a finger: to reply, and farther to edit
//! or react, with the page still going the other way.

use std::sync::Arc;

use icebreak_app_state::Compose;
use icebreak_rune_kit::{mobile::Reach, window_mobile::Pane};
use rune::{Haptic, ImpactStrength, Runtime, TouchPhase};

use super::keeps_place::{frames, rect};
use super::mobile_touch::{swipe, touch_phone};
use super::{press, settled};
use crate::window::Window;

/// A phone in a conversation, and its newest message with where it is.
fn opened(own: bool) -> (Runtime<Window>, String, f32) {
    let mut runtime = touch_phone();
    press(&mut runtime, "row");
    settled(&mut runtime, "conversation");
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("a message"));
    message.can_reply = true;
    message.can_edit = own;
    message.can_react = true;
    let item = message.item.clone();
    runtime.invalidate();
    frames(&mut runtime, 4);
    let [_, y, _, h] = rect(&runtime, &format!("more/{item}")).expect("the message");
    (runtime, item, y + h / 2.0)
}

fn replying(runtime: &Runtime<Window>) -> bool {
    matches!(
        runtime.state.client.state().compose(),
        Some(Compose::Reply { .. })
    )
}

#[test]
fn a_short_pull_replies_and_a_shorter_one_does_nothing() {
    let (mut runtime, _, y) = opened(false);
    swipe(&mut runtime, (300.0, y), (260.0, y), 0.4, 1.0);
    assert!(!replying(&runtime));
    swipe(&mut runtime, (300.0, y), (230.0, y), 0.4, 3.0);
    assert!(replying(&runtime));
    assert_eq!(runtime.state.mobile.pane, Pane::Conversation);
}

#[test]
fn a_long_pull_edits_ones_own_and_reacts_to_anothers() {
    let (mut runtime, item, y) = opened(true);
    swipe(&mut runtime, (340.0, y), (180.0, y), 0.4, 1.0);
    assert!(!replying(&runtime));
    assert_eq!(runtime.state.editing.as_deref(), Some(item.as_str()));
    let (mut runtime, item, y) = opened(false);
    swipe(&mut runtime, (340.0, y), (180.0, y), 0.4, 1.0);
    assert_eq!(
        runtime.state.picker.target,
        icebreak_rune_composer::picker::PickerTarget::React(item)
    );
}

#[test]
fn what_letting_go_does_shows_and_is_felt_and_can_be_taken_back() {
    let (mut runtime, item, y) = opened(false);
    runtime.touch(1, TouchPhase::Started, 340.0, y, 1.0);
    let mut felt = vec![];
    for (step, (x, reach)) in [
        (300.0, Reach::Nothing),
        (270.0, Reach::Near),
        (200.0, Reach::Far),
        (320.0, Reach::Nothing),
    ]
    .into_iter()
    .enumerate()
    {
        runtime.touch(1, TouchPhase::Moved, x, y, 1.1 + step as f64 / 10.0);
        runtime.frame(1.0 / 60.0);
        felt.push(runtime.take_haptics());
        assert_eq!(runtime.state.pulled(&item), Some(reach), "at {x}");
        assert!(runtime.find("message/pull").is_some());
    }
    let buzz = |strength| vec![Haptic::Impact(strength)];
    assert_eq!(
        felt,
        [
            vec![],
            buzz(ImpactStrength::Light),
            buzz(ImpactStrength::Medium),
            vec![]
        ]
    );
    runtime.touch(1, TouchPhase::Ended, 320.0, y, 1.6);
    frames(&mut runtime, 40);
    assert!(!replying(&runtime) && runtime.state.picker.target == Default::default());
    assert_eq!(runtime.state.pulled(&item), None, "back in its place");
}

#[test]
fn to_the_right_the_page_goes_as_before() {
    let (mut runtime, item, y) = opened(false);
    swipe(&mut runtime, (60.0, y), (300.0, y), 0.5, 1.0);
    assert_eq!(runtime.state.mobile.pane, Pane::Home);
    assert_eq!(runtime.state.pulled(&item), None);
}

#[test]
fn vibration_is_off_basic_or_more_as_chosen() {
    use icebreak_app_state::Action;
    use icebreak_model::voice::Command;
    use icebreak_rune_kit::mobile::Vibration;

    let (mut runtime, _, y) = opened(false);
    let mut feels = |chosen: Option<&str>| {
        match chosen {
            Some(chosen) => runtime.state.prefs.put(Vibration::KEY, &chosen),
            None => runtime.state.prefs.unset(Vibration::KEY),
        }
        runtime.take_haptics();
        runtime.touch(1, TouchPhase::Started, 340.0, y, 1.0);
        for (x, at) in [(300.0, 1.1), (270.0, 1.2), (320.0, 1.3)] {
            runtime.touch(1, TouchPhase::Moved, x, y, at);
            runtime.frame(1.0 / 60.0);
        }
        runtime.touch(1, TouchPhase::Ended, 320.0, y, 1.4);
        frames(&mut runtime, 40);
        let pulled = runtime.take_haptics().len();
        runtime.state.dispatch(Action::Voice(Command::Mute(true)));
        runtime.update(|_, _| {});
        frames(&mut runtime, 40);
        (pulled, runtime.take_haptics().len())
    };
    assert_eq!(feels(None), (1, 0), "basic is the default");
    assert_eq!(feels(Some("off")), (0, 0));
    assert_eq!(feels(Some("more")), (1, 1));
}
