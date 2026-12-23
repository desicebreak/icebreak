//! The conversation stays where it was read: under a menu or a dialog, and
//! behind a video full screen.

use std::sync::Arc;

use icebreak_model::chat::{Attachment, Video};
use rune::Runtime;

use super::mobile_nav::phone;
use super::{press, preview, settled};
use crate::window::Window;

pub(super) fn frames(runtime: &mut Runtime<Window>, count: usize) {
    for _ in 0..count {
        runtime.frame(1.0 / 60.0);
    }
}

pub(super) fn rect(runtime: &Runtime<Window>, key: &str) -> Option<[f32; 4]> {
    runtime
        .elements()
        .iter()
        .find(|e| !e.exiting && e.key.as_deref() == Some(key))
        .map(|e| e.rect)
}

/// The open room with forty messages and then one with a video that is
/// playing, `newer` messages from the end.
pub(super) fn long_with_a_video(runtime: &mut Runtime<Window>, newer: usize) -> String {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let first = messages.first().expect("a message").clone();
    for n in 0..40 {
        let mut copy = (*first).clone();
        copy.item = format!("older-{n}");
        messages.insert(n, Arc::new(copy));
    }
    let message = Arc::make_mut(messages.last_mut().expect("a message"));
    message.attachments = vec![Attachment {
        name: "clip.mp4".into(),
        size: Some(42_000),
        image: false,
        dimensions: Some((640, 360)),
        preview: None,
        preview_failed: false,
        placement: Default::default(),
        from_embed: false,
        spoiler: false,
        video: true,
        audio: false,
        gif: None,
        url: Some("https://cdn.example/clip.mp4".into()),
        description: None,
    }];
    let item = message.item.clone();
    for n in 0..newer {
        let mut copy = (*first).clone();
        copy.item = format!("newer-{n}");
        messages.push(Arc::new(copy));
    }
    let room = runtime.state.client.state().selected.clone();
    runtime.state.client.app.state.video = Some(Video {
        room: room.unwrap_or_default(),
        item: item.clone(),
        index: 0,
        audio: false,
        frames: None,
        played_ms: Some(3_000),
        duration_ms: Some(12_000),
        size: Some((640, 360)),
        loading: false,
        playing: true,
        ended: false,
        sound: true,
        muted: false,
        volume: 1.0,
        error: None,
    });
    runtime.invalidate();
    frames(runtime, 12);
    item
}

/// Full screen and back from a video `newer` messages from the end, `up`
/// points above the newest: it is where it was.
fn full_screen_and_back(runtime: &mut Runtime<Window>, newer: usize, up: f32) {
    let item = long_with_a_video(runtime, newer);
    let video = format!("video/active/{item}/0");
    let button = format!("media/fullscreen/{item}/0");
    let [x, y, w, h] = rect(runtime, "timeline").expect("the conversation");
    runtime.wheel(x + w / 2.0, y + h / 2.0, up);
    frames(runtime, 30);
    let before = rect(runtime, &video).expect("the video");
    let [_, at, _, tall] = rect(runtime, &button).expect("its button");
    assert!(
        at >= y && at + tall <= y + h,
        "out of sight: {at} in {y}+{h}"
    );
    press(runtime, &button);
    frames(runtime, 12);
    assert!(runtime.find("media/fullscreen-overlay").is_some());
    press(runtime, "media/fullscreen-close");
    frames(runtime, 30);
    assert_eq!(
        rect(runtime, &video),
        Some(before),
        "{newer} newer, up {up}"
    );
}

/// At the newest message, and scrolled up among older ones.
const PLACES: [(usize, f32); 2] = [(0, 0.0), (30, 600.0)];

#[test]
fn leaving_full_screen_keeps_the_place_on_a_phone() {
    for (newer, up) in PLACES {
        let mut runtime = phone();
        press(&mut runtime, "row");
        settled(&mut runtime, "conversation");
        full_screen_and_back(&mut runtime, newer, up);
    }
}

#[test]
fn leaving_full_screen_keeps_the_place_on_the_desktop() {
    for (newer, up) in PLACES {
        full_screen_and_back(&mut preview(), newer, up);
    }
}

#[test]
fn opening_something_over_the_window_keeps_the_place() {
    let mut phone = phone();
    press(&mut phone, "row");
    settled(&mut phone, "conversation");
    for mut runtime in [preview(), phone] {
        let item = long_with_a_video(&mut runtime, 30);
        let video = format!("video/active/{item}/0");
        let [x, y, w, h] = rect(&runtime, "timeline").expect("the conversation");
        runtime.wheel(x + w / 2.0, y + h / 2.0, 600.0);
        frames(&mut runtime, 30);
        let before = rect(&runtime, &video);
        for open in [true, false] {
            runtime.state.settings.open = open;
            runtime.invalidate();
            frames(&mut runtime, 30);
        }
        assert_eq!(rect(&runtime, &video), before);
    }
}
