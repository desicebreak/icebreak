//! The pill over a window of older messages.

use rune::Runtime;

use super::{preview, settled};
use crate::window::Window;

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

/// The element's left, top, width and height.
fn rect(runtime: &Runtime<Window>, key: &str) -> [f32; 4] {
    runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some(key) && !e.exiting)
        .unwrap_or_else(|| panic!("no element {key}"))
        .rect
}

#[test]
fn the_pill_over_older_messages_floats_and_takes_no_room() {
    let mut runtime = preview();
    let composer = settled(&mut runtime, "composer");
    let timeline = rect(&runtime, "timeline");
    runtime.state.client.app.state.detached = true;
    settle(&mut runtime);
    assert_eq!(settled(&mut runtime, "composer"), composer);
    assert_eq!(rect(&runtime, "timeline"), timeline, "no row of its own");
    let pill = rect(&runtime, "timeline/detached");
    assert!(
        pill[2] < timeline[2] - 40.0,
        "as wide as its words: {pill:?}"
    );
    assert!(pill[1] + pill[3] < timeline[1] + timeline[3], "over them");
}
