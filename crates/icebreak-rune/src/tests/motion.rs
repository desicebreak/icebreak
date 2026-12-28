//! What moves as it arrives, and what is simply there.

use super::{at_rest, mobile_pages::open_new_dm, press, preview, settled};
use crate::window::Window;
use rune::Runtime;

/// How solid the layer under the New Message dialog is drawn.
fn solid(runtime: &Runtime<Window>) -> f32 {
    let (_, opacity) = runtime.presented("new-dm/layer").expect("a dialog");
    opacity
}

fn scale(runtime: &Runtime<Window>, key: &str) -> f32 {
    let pose = runtime.presented_pose(key).expect("an element");
    pose.scale()
}

#[test]
fn a_dialog_no_press_brought_moves_in_too() {
    let mut runtime = preview();
    at_rest(&mut runtime);
    // As a reply would open it: the change comes outside any input.
    open_new_dm(&mut runtime);
    assert!(solid(&runtime) < 1.0, "it's still on its way in");
    assert!(scale(&runtime, "new-dm/modal") < 1.0, "and growing");
    at_rest(&mut runtime);
    assert!(solid(&runtime) > 0.99);
    assert!(scale(&runtime, "new-dm/modal") > 0.999);
}

#[test]
fn a_dialog_takes_presses_while_it_moves_in() {
    let mut runtime = preview();
    at_rest(&mut runtime);
    open_new_dm(&mut runtime);
    let (x, y) = runtime.find("new-dm/layer").expect("a dialog");
    assert!(solid(&runtime) < 1.0, "it's still on its way in");
    // The dimmed window beside the card, which closes it.
    runtime.pointer_move(x, 6.0);
    runtime.pointer_down(x, 6.0);
    runtime.pointer_up(x, 6.0);
    runtime.frame(1.0 / 60.0);
    assert!(y > 6.0);
    assert!(runtime.state.client.state().new_dm.is_none());
}

#[test]
fn reduced_motion_leaves_a_dialog_its_size() {
    let mut runtime = preview();
    runtime.state.prefs.put("reduce_motion", &true);
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.motion_reduced());
    open_new_dm(&mut runtime);
    assert_eq!(scale(&runtime, "new-dm/modal"), 1.0);
}

#[test]
fn a_dialog_that_closes_takes_no_presses_as_it_goes() {
    let mut runtime = preview();
    open_new_dm(&mut runtime);
    at_rest(&mut runtime);
    runtime.state.client.app.state.new_dm = None;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    // The window under it hears this at once.
    press(&mut runtime, "account/settings");
    settled(&mut runtime, "settings");
    assert!(runtime.state.settings.open);
}
