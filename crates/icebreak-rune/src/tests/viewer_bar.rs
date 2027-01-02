//! The picture viewer's bar and strip: every action its own button, each
//! with a name, all inside the window, and the other pictures a press away.

use std::sync::Arc;

use icebreak_app_state::Action;
use icebreak_model::chat::{Attachment, Delivery, Placement};
use rune::Runtime;

use super::{press, preview_on_discord, settled};
use crate::window::Window;

fn picture(name: &str, id: u32) -> Attachment {
    Attachment {
        name: name.into(),
        size: Some(2048),
        image: true,
        dimensions: Some((640, 480)),
        url: Some(format!("https://cdn.discordapp.com/attachments/12/{id}/{name}?ex=1").into()),
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        description: None,
    }
}

/// The viewer open on the first of `count` pictures of the newest message.
fn opened(count: u32) -> (Runtime<Window>, String) {
    let mut runtime = preview_on_discord();
    // A reply can be written only while Discord is connected.
    runtime.state.client.app.state.discord_mut().online = true;
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("the preview has messages"));
    message.attachments = (0..count)
        .map(|at| picture(&format!("{at}.png"), 300 + at))
        .collect();
    message.can_reply = true;
    message.can_forward = true;
    message.delivery = Delivery::default();
    let item = message.item.clone();
    runtime.state.dispatch(Action::ViewImage {
        item: item.clone(),
        index: 0,
    });
    runtime.invalidate();
    settled(&mut runtime, "viewer/close");
    (runtime, item)
}

#[test]
fn every_action_is_a_button_of_the_bar() {
    let (runtime, _) = opened(1);
    let mut last = 0.0;
    for key in [
        "viewer/zoom",
        "viewer/copy-image",
        "viewer/copy-link",
        "viewer/save",
        "viewer/open-link",
        "viewer/reply",
        "viewer/forward",
        "viewer/jump",
        "viewer/copy-id",
        "viewer/close",
    ] {
        let (x, _) = runtime.find(key).unwrap_or_else(|| panic!("no `{key}`"));
        assert!(x > last && x < crate::SIZE.0, "`{key}` at {x}");
        last = x;
    }
    assert!(runtime.find("viewer/details").is_some());
    assert!(runtime.find("viewer/strip").is_none(), "one picture");
}

#[test]
fn a_press_in_the_strip_shows_that_picture() {
    let (mut runtime, _) = opened(5);
    for index in [3, 1, 4, 0] {
        press(&mut runtime, &format!("viewer/thumb/{index}"));
        let viewer = runtime.state.client.state().viewer.as_ref();
        assert_eq!(viewer.expect("it stays open").index, index);
    }
}

#[test]
fn reply_and_forward_leave_the_viewer() {
    let (mut runtime, item) = opened(1);
    press(&mut runtime, "viewer/reply");
    let state = runtime.state.client.state();
    assert!(state.viewer.is_none());
    assert!(state.compose().is_some(), "a reply is being written");

    runtime.state.dispatch(Action::ViewImage { item, index: 0 });
    runtime.invalidate();
    press(&mut runtime, "viewer/forward");
    let state = runtime.state.client.state();
    assert!(state.viewer.is_none());
    assert!(state.forwarding.is_some(), "the forward dialog opens");
}

#[test]
fn what_was_copied_is_ticked_until_another_is() {
    let (mut runtime, item) = opened(2);
    let copied = |runtime: &Runtime<Window>| runtime.state.areas.messages.zoom.copied;
    press(&mut runtime, "viewer/copy-link");
    let first = copied(&runtime).expect("the link was copied");
    assert_eq!((first.1, first.2), (0, "viewer/copy-link"));
    press(&mut runtime, "viewer/copy-id");
    assert_eq!(copied(&runtime).map(|it| it.2), Some("viewer/copy-id"));
    // Opened again, nothing is.
    runtime.state.dispatch(Action::CloseImage);
    runtime.state.dispatch(Action::ViewImage { item, index: 0 });
    let request = runtime
        .state
        .client
        .state()
        .viewer
        .as_ref()
        .map(|it| it.request);
    assert_ne!(request, copied(&runtime).map(|it| it.0));
}
