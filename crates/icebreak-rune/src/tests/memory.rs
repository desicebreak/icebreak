//! The window while memory is short: what it gives back changes nothing on
//! screen, and is asked for again where it's scrolled to.

use std::sync::Arc;

use icebreak_app_account::prelude::*;
use icebreak_model::chat::{Picture, Pixels};
use rune::Runtime;

use super::preview;
use crate::memory::WindowMemory;
use crate::window::Window;

/// The preview's room with `count` messages, each from someone whose avatar
/// is decoded, and as the window is where pictures are fetched.
fn long_room(count: usize) -> Runtime<Window> {
    icebreak_rune_kit::pictures::install();
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    let like = state.messages[0].clone();
    let messages = (0..count)
        .map(|at| {
            let mut message = (*like).clone();
            message.item = format!("m{at}");
            message.avatar = Some(avatar(at));
            // An hour apart, so that each shows its sender.
            message.timestamp = 1_700_000_000 + 3600 * at as u64;
            Arc::new(message)
        })
        .collect();
    state.messages = Arc::new(messages);
    for at in 0..count {
        let picture = Arc::new(Picture {
            width: 2,
            height: 2,
            rgba: Pixels::new(2, 2, [200, 120, 40, 255].repeat(4)),
            animation: None,
        });
        state.pictures.insert(avatar(at), picture);
    }
    state.preview = false;
    state.primary_mut().signed_in = Some("1".into());
    runtime.invalidate();
    settle(&mut runtime);
    runtime
}

fn avatar(at: usize) -> String {
    format!("https://cdn.example/avatars/{at}.png")
}

fn settle(runtime: &mut Runtime<Window>) {
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
}

fn decoded(runtime: &Runtime<Window>, at: usize) -> bool {
    runtime
        .state
        .client
        .state()
        .pictures
        .contains_key(&avatar(at))
}

#[test]
fn giving_memory_back_changes_nothing_on_screen() {
    let mut runtime = long_room(300);
    assert!(decoded(&runtime, 0), "nothing was let go yet");
    // Redrawn once, as it is after: the first redraw drops rows built ahead
    // off screen, which numbers the elements anew.
    runtime.invalidate();
    settle(&mut runtime);
    let before = runtime.frame_snapshot(0.0).snapshot;

    runtime.state.give_memory_back();
    runtime.invalidate();
    let after = runtime.frame_snapshot(0.0).snapshot;

    assert!(before == after, "the screen changed");
    assert!(decoded(&runtime, 299), "the newest is on screen");
    assert!(!decoded(&runtime, 0), "the oldest is far from it");
}

#[test]
fn scrolling_back_asks_for_the_pictures_let_go_of() {
    let mut runtime = long_room(300);
    runtime.state.give_memory_back();
    runtime.invalidate();
    settle(&mut runtime);
    let asked =
        |runtime: &Runtime<Window>, at| runtime.state.client.app.picture_requested(&avatar(at));
    assert!(!asked(&runtime, 0) && !decoded(&runtime, 0));

    let (x, y) = runtime.find("composer").expect("the composer shows");
    for _ in 0..200 {
        runtime.wheel(x, y - 300.0, 2000.0);
        settle(&mut runtime);
        if asked(&runtime, 0) {
            break;
        }
    }
    assert!(
        asked(&runtime, 0),
        "the first message's avatar is asked for"
    );
}
