//! The list of direct messages: a conversation that comes in at the top shows.

use std::sync::Arc;

use icebreak_app_state::Navigation;
use icebreak_model::activity::{Activity, Kind};
use icebreak_model::chat::{ChatRoom, Nameplate, Presence};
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

/// The list with `rows` scrolled past.
fn scrolled(rows: f32) -> Runtime<Window> {
    let mut runtime = long();
    let (x, y) = runtime.find("dm-3").expect("a row");
    runtime.wheel(x, y, -44.0 * rows);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    runtime
}

#[test]
fn a_list_a_few_rows_down_goes_up_to_who_writes() {
    let mut runtime = scrolled(2.0);
    assert!(below_top(&runtime, "dm-0").is_none_or(|at| at < -40.0));
    writes(&mut runtime, "dave");
    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
    let at = below_top(&runtime, "dave").expect("Dave's row");
    assert!((0.0..10.0).contains(&at), "{at}");
}

#[test]
fn a_list_far_down_moves_for_who_writes() {
    let mut runtime = scrolled(9.0);
    let before = below_top(&runtime, "dm-12").expect("scrolled to");
    writes(&mut runtime, "dave");
    let after = below_top(&runtime, "dm-12").expect("still there");
    assert!((after - before - 44.0).abs() < 1.0, "{before} {after}");
}

/// Whether an element `key` is drawn.
fn shows(runtime: &Runtime<Window>, key: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|element| element.key.as_deref() == Some(key))
}

/// The colour `words` are drawn in.
fn ink(runtime: &Runtime<Window>, words: &str) -> Option<rune::Color> {
    runtime
        .elements()
        .iter()
        .find(|element| element.text.as_deref() == Some(words))
        .and_then(|element| element.text_color)
}

#[test]
fn one_listed_already_shows_what_comes_and_moves_up() {
    let mut runtime = long();
    assert!(!shows(&runtime, "row/unread"));
    let state = &mut runtime.state.client.app.state;
    let mut room = state.rooms.remove(5);
    Arc::make_mut(&mut room).unread = 1;
    state.rooms.insert(0, room);
    state.list_changes += 1;
    runtime.invalidate();
    settled(&mut runtime, "dm-5");
    assert!(shows(&runtime, "row/unread"));
    let at = below_top(&runtime, "dm-5").expect("its row");
    assert!((0.0..10.0).contains(&at), "{at}");
}

#[test]
fn the_list_is_one_grey_till_the_pointer_is_on_a_row() {
    let mut runtime = long();
    let state = &mut runtime.state.client.app.state;
    for (at, muted) in [(1, false), (2, true)] {
        let room = Arc::make_mut(&mut state.rooms[at]);
        room.muted = muted;
        room.presence = Some(Presence::Online);
        let chess = Activity::new(Kind::Playing, "Chess");
        room.activity = chess.line();
        room.activities = vec![chess].into();
        room.nameplate = Some(Arc::new(Nameplate {
            picture: "plate/static".into(),
            colors: Some([0x112233, 0x445566]),
        }));
    }
    state.list_changes += 1;
    runtime.invalidate();
    let (x, y) = settled(&mut runtime, "dm-2");
    let muted = runtime.state.look.muted;
    for words in ["Person 1", "Person 2", "Person 3", "Chess"] {
        assert_eq!(ink(&runtime, words), Some(muted), "{words}");
    }
    runtime.pointer_move(x, y);
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
    assert_eq!(ink(&runtime, "Person 2"), Some(runtime.state.look.text));
    assert_eq!(ink(&runtime, "Person 1"), Some(muted));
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
