//! Headless tests for a row dragged out of the sidebar onto the
//! conversation's right half, for the plugin that takes row drags
//! (`row_drags`).

use icebreak_core::plugins::Input;

use super::preview;
use crate::window::Window;

fn rect(runtime: &rune::Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key))
        .map(|e| e.rect)
        .unwrap_or_else(|| panic!("no element {key}"))
}

/// The preview with a plugin taking row drags, and a room other than the
/// open one to drag.
/// Where the sidebar row named `name` is, at its middle.
fn row_at(runtime: &rune::Runtime<Window>, name: &str) -> (f32, f32) {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("row") && e.label.as_deref() == Some(name))
        .map(|e| (e.rect[0] + e.rect[2] / 2.0, e.rect[1] + e.rect[3] / 2.0))
        .unwrap_or_else(|| panic!("no row {name}"))
}

fn with_taker() -> (rune::Runtime<Window>, String) {
    let mut runtime = preview();
    let state = runtime.state.client.state();
    let other = state
        .rooms
        .iter()
        .find(|room| Some(room.id.as_str()) != state.selected.as_deref() && !room.voice)
        .map(|room| String::from(room.id.as_str()))
        .expect("a second room");
    runtime.state.plugins_ui.rows.taker = Some("com.example.rows".into());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    (runtime, other)
}

#[test]
fn a_row_dragged_onto_the_right_half_tells_the_plugin() {
    let (mut runtime, other) = with_taker();
    assert!(runtime.find("plugin-row-zone").is_none(), "no zone yet");
    let (fx, fy) = row_at(&runtime, &name_of(&runtime, &other));
    let [cx, cy, cw, ch] = rect(&runtime, "conversation");
    let (tx, ty) = (cx + cw * 0.75, cy + ch / 2.0);
    runtime.pointer_move(fx, fy);
    runtime.pointer_down(fx, fy);
    runtime.pointer_move(fx + 20.0, fy);
    runtime.pointer_move(tx - 10.0, ty);
    runtime.pointer_move(tx, ty);
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.plugins_ui.rows.dragging(),
        Some(other.as_str())
    );
    let [zx, _, zw, _] = rect(&runtime, "plugin-row-zone");
    assert!(
        (zx - (cx + cw / 2.0)).abs() < 2.0 && (zw - cw / 2.0).abs() < 2.0,
        "the right half"
    );
    runtime.pointer_move(tx + 1.0, ty);
    runtime.frame(1.0 / 60.0);
    assert!(
        runtime.state.plugins_ui.rows.over(),
        "lit under the pointer"
    );
    runtime.pointer_up(tx, ty);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.plugins_ui.rows.dragging().is_none());
    assert_eq!(
        runtime.state.plugins_ui.strip.told,
        [Input::RowDrop {
            plugin: "com.example.rows".into(),
            room: other,
            zone: "beside".into()
        }]
    );
}

#[test]
fn a_row_let_go_elsewhere_tells_nothing() {
    let (mut runtime, other) = with_taker();
    let (fx, fy) = row_at(&runtime, &name_of(&runtime, &other));
    runtime.pointer_move(fx, fy);
    runtime.pointer_down(fx, fy);
    runtime.pointer_move(fx + 20.0, fy + 30.0);
    runtime.pointer_up(fx + 20.0, fy + 30.0);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.plugins_ui.strip.told.is_empty());
    assert!(runtime.find("plugin-row-zone").is_none());
}

#[test]
fn no_row_drags_without_a_taker() {
    let mut runtime = preview();
    runtime.frame(1.0 / 60.0);
    let state = runtime.state.client.state();
    let other = state
        .rooms
        .iter()
        .find(|room| Some(room.id.as_str()) != state.selected.as_deref())
        .map(|room| String::from(room.id.as_str()))
        .expect("a second room");
    let (fx, fy) = row_at(&runtime, &name_of(&runtime, &other));
    runtime.pointer_move(fx, fy);
    runtime.pointer_down(fx, fy);
    runtime.pointer_move(fx + 200.0, fy);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("plugin-row-zone").is_none());
}

fn name_of(runtime: &rune::Runtime<Window>, room: &str) -> String {
    runtime
        .state
        .client
        .state()
        .rooms
        .iter()
        .find(|listed| listed.id == room)
        .map(|listed| listed.name.clone())
        .expect("the room")
}
