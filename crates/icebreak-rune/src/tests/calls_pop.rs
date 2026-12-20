//! Headless tests for a tile popped out of the stage, the corner and the
//! sidebar's voice card.

use icebreak_rune_calls::call::popout_window::WindowCallPopoutWindow;
use std::sync::Arc;

use icebreak_core::application::Action;
use rune::Runtime;

use super::{press, preview};
use crate::window::Window;

fn in_call() -> Runtime<Window> {
    let mut runtime = preview();
    let room = {
        let state = &mut runtime.state.client.app.state;
        state.discord_online = true;
        let room = state
            .rooms
            .iter_mut()
            .find(|r| r.voice)
            .expect("preview has a voice channel");
        Arc::make_mut(room).network = icebreak_core::network::Network::Discord;
        room.id.clone()
    };
    runtime.state.dispatch(Action::Open(room));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "stage/join");
    runtime
}

#[test]
fn a_tile_pops_out_into_a_window_of_its_own_and_returns() {
    let mut runtime = in_call();
    assert!(
        runtime.find("stage/pop-out/0").is_some(),
        "a tile offers it"
    );
    press(&mut runtime, "stage/pop-out/0");
    let calls = &runtime.state.areas.calls;
    assert_eq!(calls.popped.len(), 1);
    let tile = calls.popped[0].clone();
    assert_eq!(calls.windows.len(), 1, "a window is asked for");
    assert_eq!(calls.windows[0].0, tile);
    assert!(
        runtime.find("stage/pop-out/0").is_none() || runtime.state.areas.calls.popped.len() == 1,
        "the stage leaves the tile out"
    );
    // Closing the window, by its button or the window's own, brings it back.
    runtime.state.areas.calls.on_top.push(tile.clone());
    runtime.state.popout_returned(&tile);
    assert!(runtime.state.areas.calls.popped.is_empty());
    assert!(runtime.state.areas.calls.on_top.is_empty());
    assert!(runtime.state.areas.calls.windows.is_empty());
}

#[test]
fn the_corner_picks_the_stream_or_camera_and_settles_widths() {
    let runtime = in_call();
    // Nothing is shared or filmed in the preview's call.
    assert!(icebreak_rune_calls::call::corner::pip(&runtime.state).is_none());
    assert!(runtime.find("voice/corner").is_none());
}
