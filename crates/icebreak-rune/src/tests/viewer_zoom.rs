//! The picture viewer's zoom: the bar's toggle, a click about a point, a
//! drag and the wheel moving the zoomed picture, and stepping fitting it back.

use std::sync::Arc;

use icebreak_app_state::Action;
use icebreak_model::chat::{Attachment, Picture, Pixels, Placement};
use rune::{Runtime, TouchPhase};

use super::{press, preview, settled};
use crate::window::Window;

fn attachment(name: &str) -> Attachment {
    Attachment {
        name: name.into(),
        size: Some(1024),
        image: true,
        dimensions: Some((4000, 3000)),
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(Arc::from("https://example.invalid/a.png")),
        description: None,
    }
}

/// A viewer open on a 2000 × 1000 picture, with a second to step to.
fn opened() -> (Runtime<Window>, String) {
    let mut runtime = preview();
    let item = {
        let state = &mut runtime.state.client.app.state;
        let messages = Arc::make_mut(&mut state.messages);
        let message = Arc::make_mut(messages.last_mut().expect("preview has messages"));
        message.attachments = vec![attachment("first.png"), attachment("second.png")];
        message.item.clone()
    };
    runtime.state.dispatch(Action::ViewImage {
        item: item.clone(),
        index: 0,
    });
    for index in 0..2 {
        let picture = Picture {
            width: 2000,
            height: 1000,
            rgba: Pixels::new(2000, 1000, vec![200; 2000 * 1000 * 4]),
            animation: None,
        };
        runtime
            .state
            .client
            .app
            .state
            .viewer
            .as_mut()
            .unwrap()
            .pictures
            .insert(index, Some(Ok(Arc::new(picture))));
    }
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    settled(&mut runtime, "viewer/room");
    (runtime, item)
}

fn drawn(runtime: &Runtime<Window>, item: &str) -> (bool, [f32; 2]) {
    let drawn = runtime.state.areas.messages.zoom.drawn(item, 0);
    (drawn.zoomed(), drawn.offset)
}

#[test]
fn the_bars_toggle_zooms_in_about_the_middle_and_out() {
    let (mut runtime, item) = opened();
    assert_eq!(drawn(&runtime, &item), (false, [0.0; 2]));
    press(&mut runtime, "viewer/zoom");
    assert_eq!(drawn(&runtime, &item), (true, [0.0; 2]));
    press(&mut runtime, "viewer/zoom");
    assert!(!drawn(&runtime, &item).0);
}

#[test]
fn a_click_zooms_in_about_the_point_and_another_fits_it_back() {
    let (mut runtime, item) = opened();
    let (x, y) = settled(&mut runtime, "viewer/room");
    // A little left of and above the middle, over the picture.
    let (x, y) = (x - 100.0, y - 40.0);
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);
    let (zoomed, offset) = drawn(&runtime, &item);
    assert!(zoomed, "a click on the picture zooms in");
    assert!(
        offset[0] > 0.0 && offset[1] > 0.0,
        "{offset:?} follows the point"
    );

    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);
    assert!(
        !drawn(&runtime, &item).0,
        "a click without a drag fits it back"
    );
}

/// Clicks `(x, y)` in a viewer just opened; true when that closed it.
fn closes(at: impl Fn([f32; 4], [f32; 4]) -> (f32, f32)) -> bool {
    let (mut runtime, _) = opened();
    settled(&mut runtime, "viewer/room");
    let rect = |key: &str| {
        let elements = runtime.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("no {key}")).rect
    };
    let (x, y) = at(rect("viewer/room"), rect("viewer/picture"));
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_up(x, y);
    runtime.frame(1.0 / 60.0);
    runtime.state.client.state().viewer.is_none()
}

#[test]
fn a_click_anywhere_beside_the_picture_closes_the_viewer() {
    let middle = |[x, y, w, h]: [f32; 4]| (x + w / 2.0, y + h / 2.0);
    assert!(!closes(|_, picture| middle(picture)));
    assert!(!closes(|_, [x, y, ..]| (x + 12.0, y + 12.0)));
    assert!(closes(|room, picture| (middle(room).0, picture[1] - 8.0)));
    assert!(closes(|[x, _, w, _], [_, y, _, h]| (
        x + w / 2.0,
        y + h + 8.0
    )));
    assert!(closes(|_, _| (4.0, 300.0)), "the edge around the room");
    assert!(closes(|[x, y, ..], _| (x + 200.0, y - 30.0)), "the bar");
}

#[test]
fn a_zoomed_picture_is_moved_by_a_drag_and_the_wheel_and_held_over_the_room() {
    let (mut runtime, item) = opened();
    press(&mut runtime, "viewer/zoom");
    let (x, y) = settled(&mut runtime, "viewer/room");
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_move(x - 60.0, y - 30.0);
    runtime.frame(1.0 / 60.0);
    runtime.pointer_up(x - 60.0, y - 30.0);
    runtime.frame(1.0 / 60.0);
    let (zoomed, offset) = drawn(&runtime, &item);
    assert!(zoomed, "a drag past the slop doesn't fit it back");
    assert_eq!(offset, [-60.0, -30.0]);

    runtime.wheel_xy(x, y, 0.0, -50.0);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    assert_ne!(drawn(&runtime, &item).1, offset, "the wheel moves it");

    // Far past the edge: held where the picture still covers the room.
    runtime.pointer_move(x, y);
    runtime.pointer_down(x, y);
    runtime.pointer_move(x + 5000.0, y + 5000.0);
    runtime.pointer_up(x + 5000.0, y + 5000.0);
    runtime.frame(1.0 / 60.0);
    let held = drawn(&runtime, &item).1;
    assert!(held[0] < 5000.0 && held[1] < 5000.0, "{held:?}");
}

#[test]
fn stepping_to_another_picture_fits_it() {
    let (mut runtime, item) = opened();
    press(&mut runtime, "viewer/zoom");
    assert!(drawn(&runtime, &item).0);
    press(&mut runtime, "viewer/next");
    let shown = runtime.state.client.state().viewer.as_ref().unwrap().index;
    assert_eq!(shown, 1);
    assert!(!runtime.state.areas.messages.zoom.drawn(&item, 1).zoomed());
    assert!(runtime.find("viewer/zoom").is_some());
}

#[test]
fn the_picture_shows_at_its_size_shrunk_into_the_room() {
    // Each test may run in its own process. Install before Pixels::new.
    icebreak_rune_kit::pictures::install();
    let (runtime, _) = opened();
    let elements = runtime.elements();
    let of = |key: &str| {
        let element = elements.iter().find(|e| e.key.as_deref() == Some(key));
        element.unwrap_or_else(|| panic!("no `{key}`")).rect
    };
    let [_, _, room_w, room_h] = of("viewer/room");
    let [_, _, width, height] = of("viewer/picture");
    // 2000 × 1000 is wider and taller than the room: it fills one side.
    assert!(width <= room_w + 0.5 && height <= room_h + 0.5);
    assert!((width - room_w).abs() < 1.0 || (height - room_h).abs() < 1.0);
    assert!((width / height - 2.0).abs() < 0.01, "{width} × {height}");
}

/// A finger down and up at `(x, y)`, `at` seconds in.
fn tap(runtime: &mut Runtime<Window>, x: f32, y: f32, at: f64) {
    runtime.touch(1, TouchPhase::Started, x, y, at);
    runtime.frame(1.0 / 60.0);
    runtime.touch(1, TouchPhase::Ended, x, y, at + 0.03);
    runtime.frame(1.0 / 60.0);
}

#[test]
fn a_finger_zooms_with_a_double_tap_and_not_a_single_one() {
    let (mut runtime, item) = opened();
    let (x, y) = settled(&mut runtime, "viewer/room");
    tap(&mut runtime, x, y, 1.0);
    assert!(!drawn(&runtime, &item).0, "one tap leaves it be");
    tap(&mut runtime, x, y, 1.12);
    assert!(drawn(&runtime, &item).0, "the second zooms in");
}

#[test]
fn a_pinch_zooms_and_pinching_back_fits_the_picture() {
    let (mut runtime, item) = opened();
    let (x, y) = settled(&mut runtime, "viewer/room");
    let pinch = |runtime: &mut Runtime<Window>, from: f32, to: f32, at: f64| {
        runtime.touch(1, TouchPhase::Started, x - from, y, at);
        runtime.touch(2, TouchPhase::Started, x + from, y, at);
        for step in 1..=10_u8 {
            let apart = from + (to - from) * f32::from(step) / 10.0;
            let now = at + f64::from(step) / 60.0;
            runtime.touch(1, TouchPhase::Moved, x - apart, y, now);
            runtime.touch(2, TouchPhase::Moved, x + apart, y, now);
            runtime.frame(1.0 / 60.0);
        }
        runtime.touch(1, TouchPhase::Ended, x - to, y, at + 0.2);
        runtime.touch(2, TouchPhase::Ended, x + to, y, at + 0.2);
        runtime.frame(1.0 / 60.0);
    };
    pinch(&mut runtime, 40.0, 120.0, 1.0);
    let scale = runtime.state.areas.messages.zoom.scale;
    assert!(scale > 1.5, "fingers apart zoom in: {scale}");
    pinch(&mut runtime, 160.0, 20.0, 2.0);
    assert!(!drawn(&runtime, &item).0, "together they fit it back");
}

#[test]
fn a_finger_pulls_the_fitted_picture_to_the_next() {
    let (mut runtime, _) = opened();
    let (x, y) = settled(&mut runtime, "viewer/room");
    let index =
        |runtime: &Runtime<Window>| runtime.state.client.state().viewer.as_ref().unwrap().index;
    let pull = |runtime: &mut Runtime<Window>, by: f32, at: f64| {
        runtime.touch(1, TouchPhase::Started, x, y, at);
        for step in 1..=10_u8 {
            let now = at + f64::from(step) / 10.0;
            let to = x + by * f32::from(step) / 10.0;
            runtime.touch(1, TouchPhase::Moved, to, y, now);
            runtime.frame(1.0 / 60.0);
        }
        runtime.touch(1, TouchPhase::Ended, x + by, y, at + 1.1);
        for _ in 0..30 {
            runtime.frame(1.0 / 60.0);
        }
    };
    pull(&mut runtime, -60.0, 1.0);
    assert_eq!(index(&runtime), 0, "a short slow pull springs back");
    pull(&mut runtime, -400.0, 3.0);
    assert_eq!(index(&runtime), 1, "a long one steps on");
}
