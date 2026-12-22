//! Names drawn in their display name font where their colours show.

use std::sync::Arc;

use icebreak_app_state::{Action, Navigation, OverlayAction};
use icebreak_model::chat::{Friend, NameStyle, Presence};
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

/// Jellybean (Chicle), far narrower than DM Sans.
const NARROW: u8 = 4;
const NAME: &str = "Some Longer Name";

fn width(runtime: &mut Runtime<Window>, key: &str) -> f32 {
    runtime.invalidate();
    settled(runtime, key);
    runtime
        .elements()
        .iter()
        .find(|element| element.text.as_deref() == Some(NAME))
        .expect("the name shows")
        .rect[2]
}

/// The name's width with its style shown, then with styles off.
fn widths(runtime: &mut Runtime<Window>, key: &str) -> (f32, f32) {
    let styled = width(runtime, key);
    runtime.state.prefs.put("name_styles", &false);
    (styled, width(runtime, key))
}

#[test]
fn a_friend_is_named_in_their_font_where_styles_show() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.discord_mut().user = Some("100".into());
    state.discord_mut().friends = vec![Friend {
        id: "2".into(),
        name: NAME.into(),
        nickname: None,
        avatar: None,
        decoration: None,
        presence: Some(Presence::Online),
        activity: None,
        activities: Arc::from([]),
        since: None,
        tag: None,
        style: Some(Arc::new(NameStyle::new(NARROW, 1, &[0xff0000]))),
    }]
    .into();
    runtime
        .state
        .dispatch(Action::Overlay(OverlayAction::Navigate(
            Navigation::DirectMessages,
        )));
    runtime.invalidate();
    press(&mut runtime, "dm/friends");
    let (styled, plain) = widths(&mut runtime, "friend/2");
    assert!(styled < plain - 10.0, "{styled} against {plain}");
}

#[test]
fn a_member_is_named_in_their_font_where_styles_show() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let members = state.members.as_mut().unwrap().as_mut().unwrap();
    let person = &mut Arc::make_mut(members)[0];
    let row = format!("member/{}", person.id);
    person.name = NAME.into();
    person.presence = Some(Presence::Online);
    person.color_end = None;
    person.style = Some(Arc::new(NameStyle::new(NARROW, 1, &[0xff0000])));
    let (styled, plain) = widths(&mut runtime, &row);
    assert!(styled < plain - 10.0, "{styled} against {plain}");
}
