//! Peeking at a channel with Alt held over its row in the sidebar.

use rune::{Mods, PhysicalInput, Runtime};

use super::preview;
use crate::window::Window;

fn frames(runtime: &mut Runtime<Window>, count: usize) {
    for _ in 0..count {
        runtime.frame(1.0 / 60.0);
    }
}

fn alt(runtime: &mut Runtime<Window>, held: bool) {
    runtime.physical_input(PhysicalInput::Modifiers(Mods {
        alt: held,
        ..Mods::default()
    }));
    runtime.frame(1.0 / 60.0);
}

/// The middle of the row showing `name`.
fn row_of(runtime: &Runtime<Window>, name: &str) -> (f32, f32) {
    let all = runtime.elements();
    let e = all
        .iter()
        .find(|e| e.text.as_deref() == Some(name) && !e.exiting)
        .unwrap_or_else(|| panic!("no row {name}"));
    (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0)
}

fn another_room(runtime: &Runtime<Window>) -> (String, String) {
    let state = runtime.state.client.state();
    state
        .rooms
        .iter()
        .find(|room| {
            state.selected.as_deref() != Some(room.id.as_str())
                && !room.locked
                && !room.forum
                && !room.direct
                && state.rooms.iter().any(|r| r.id == room.id)
        })
        .map(|room| (room.id.clone(), room.name.clone()))
        .expect("the preview has another channel")
}

#[test]
fn alt_over_a_row_peeks_at_its_room_once_the_pointer_settles_and_letting_go_closes_it() {
    let mut runtime = preview();
    runtime.state.around.focused = true;
    runtime.state.prefs.put("peek_channels", &true);
    runtime.invalidate();
    frames(&mut runtime, 4);
    let (id, name) = another_room(&runtime);
    let (x, y) = row_of(&runtime, &name);
    runtime.pointer_move(x - 4.0, y);
    runtime.pointer_move(x, y);
    frames(&mut runtime, 2);
    assert!(
        runtime.state.client.state().peek.is_none(),
        "no Alt, no peek"
    );

    alt(&mut runtime, true);
    assert!(
        runtime.state.client.state().peek.is_none(),
        "a row is asked for once the pointer has settled on it"
    );
    frames(&mut runtime, 30);
    let peek = runtime.state.client.state().peek.as_ref().expect("peeking");
    assert_eq!(peek.room, id);
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .selected
            .as_deref()
            .map(|s| s != id),
        Some(true),
        "nothing is opened"
    );
    assert!(
        runtime.find("peek").is_some(),
        "the card shows beside the list"
    );

    alt(&mut runtime, false);
    assert!(
        runtime.state.client.state().peek.is_none(),
        "letting go of Alt closes it"
    );
    frames(&mut runtime, 2);
    assert!(runtime.find("peek").is_none());
}

#[test]
fn without_its_setting_alt_peeks_at_nothing() {
    let mut runtime = preview();
    runtime.state.around.focused = true;
    runtime.invalidate();
    frames(&mut runtime, 4);
    let (_, name) = another_room(&runtime);
    let (x, y) = row_of(&runtime, &name);
    runtime.pointer_move(x, y);
    alt(&mut runtime, true);
    frames(&mut runtime, 30);
    assert!(runtime.state.client.state().peek.is_none());
}
