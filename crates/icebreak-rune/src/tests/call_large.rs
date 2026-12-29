//! A shared screen shown large in a DM's call: it takes the room the window
//! has, in the screen's own shape.

use std::sync::Arc;

use icebreak_app_state::Action;
use icebreak_model::{
    capability::Capability,
    frames::Frames,
    voice::{Resolution, SharePhase, Sharing},
};
use icebreak_rune_kit::{ui::call::Focus, window::Window};
use rune::Runtime;

use super::{at_rest, press, preview};

/// The large tile of a `source` screen shared in a DM's call, in a window
/// of `size`.
fn large(size: (f32, f32), source: (u32, u32)) -> ([f32; 4], [f32; 4]) {
    let mut rt = preview();
    rt.set_viewport(size, 1.0);
    let dm = {
        let rooms = &mut rt.state.client.app.state.rooms;
        let dm = rooms.iter_mut().find(|room| room.direct).expect("a DM");
        let dm = Arc::make_mut(dm);
        dm.voice = true;
        dm.capabilities.insert(Capability::DmCalls);
        dm.incoming = true;
        dm.id.clone()
    };
    rt.state.dispatch(Action::Open(dm));
    rt.invalidate();
    rt.frame(1.0 / 60.0);
    press(&mut rt, "voice/incoming-accept");
    rt.state.client.app.state.voice.sharing = Some(Sharing {
        phase: SharePhase::Live,
        resolution: Resolution::Source,
        source_size: Some(source),
        source_title: None,
        gpu_encoding_fallback: false,
        frames: Arc::new(Frames::create(16, 16).unwrap()),
        viewers: vec![],
    });
    rt.state.areas.calls.focus = Some(Focus::OwnScreen);
    rt.invalidate();
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    at_rest(&mut rt);
    let rect = |rt: &Runtime<Window>, key: &str| {
        let elements = rt.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("no {key}")).rect
    };
    (rect(&rt, "voice/sharing"), rect(&rt, "voice/dm-call"))
}

#[test]
fn a_shared_screen_shown_large_takes_the_windows_room() {
    let (small, _) = large((1280.0, 760.0), (1920, 1080));
    let (tall, panel) = large((1720.0, 1400.0), (1920, 1080));
    let (ultrawide, _) = large((1720.0, 1400.0), (3440, 1440));
    let sizes = format!("{small:?} {tall:?} {ultrawide:?} {panel:?}");
    println!("{sizes}");
    assert!(tall[3] > small[3] * 2.0, "{sizes}");
    let shape = ultrawide[3] / ultrawide[2];
    assert!((shape - 1440.0 / 3440.0).abs() < 0.01, "no bars: {sizes}");
    assert!(ultrawide[2] >= tall[2], "{sizes}");
    // The messages keep their part of the window.
    assert!(panel[1] + panel[3] <= 1400.0 - 240.0, "{sizes}");
}
