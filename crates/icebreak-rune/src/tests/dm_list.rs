//! The list of direct messages: a conversation that comes in at the top shows.

use std::sync::Arc;

use icebreak_app_state::Navigation;
use icebreak_model::chat::ChatRoom;
use rune::Runtime;

use super::{press, preview, settled};
use crate::window::Window;

/// A conversation with `name`, as `like` but for who it's with.
fn dm(like: &ChatRoom, id: &str, name: &str) -> Arc<ChatRoom> {
    Arc::new(ChatRoom {
        id: id.into(),
        name: name.into(),
        direct: true,
        ..like.clone()
    })
}

/// The DM list with more conversations than fit.
fn long() -> Runtime<Window> {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.navigation = Navigation::DirectMessages;
    let like = state.rooms[0].clone();
    state.rooms = (0..60)
        .map(|n| dm(&like, &format!("dm-{n}"), &format!("Person {n}")))
        .collect();
    state.list_changes += 1;
    runtime.invalidate();
    settled(&mut runtime, "dm-0");
    runtime
}

/// `id` writes for the first time.
fn writes(runtime: &mut Runtime<Window>, id: &str) {
    let state = &mut runtime.state.client.app.state;
    let mut room = dm(&state.rooms[0], id, id);
    Arc::make_mut(&mut room).unread = 1;
    state.rooms.insert(0, room);
    state.list_changes += 1;
    runtime.invalidate();
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
}

/// How far down the list's own top `key` is.
fn below_top(runtime: &Runtime<Window>, key: &str) -> Option<f32> {
    let rect = |key: &str| {
        let elements = runtime.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.map(|e| e.rect)
    };
    Some(rect(key)?[1] - rect("sidebar/list")?[1])
}

#[test]
fn someone_new_shows_at_the_top_of_a_list_that_scrolls() {
    let mut runtime = long();
    writes(&mut runtime, "dave");
    let at = below_top(&runtime, "dave").expect("Dave's row");
    assert!((0.0..10.0).contains(&at), "{at}");
}

#[test]
fn a_list_scrolled_down_holds_its_place() {
    let mut runtime = long();
    let (x, y) = runtime.find("dm-3").expect("a row");
    runtime.wheel(x, y, -400.0);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    let before = below_top(&runtime, "dm-12").expect("scrolled to");
    writes(&mut runtime, "dave");
    let after = below_top(&runtime, "dm-12").expect("still there");
    assert!((before - after).abs() < 1.0, "{before} {after}");
}

#[test]
fn opening_one_from_the_rail_shows_its_row_and_the_next_to_come() {
    let mut runtime = long();
    writes(&mut runtime, "dave");
    let (x, y) = runtime.find("dm-3").expect("a row");
    runtime.wheel(x, y, -400.0);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(below_top(&runtime, "dave").is_none_or(|at| at < 0.0));
    press(&mut runtime, "rail/dm/dave");
    for _ in 0..90 {
        runtime.frame(1.0 / 60.0);
    }
    let at = below_top(&runtime, "dave").expect("Dave's row");
    assert!((0.0..10.0).contains(&at), "{at}");
    writes(&mut runtime, "erin");
    let at = below_top(&runtime, "erin").expect("Erin's row");
    assert!((0.0..10.0).contains(&at), "{at}");
}
