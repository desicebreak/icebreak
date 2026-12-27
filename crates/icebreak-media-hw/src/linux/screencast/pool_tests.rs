//! How many buffers a captured screen comes in, from the test screen's
//! PipeWire source, which gives two unless asked for more, as
//! xdg-desktop-portal-wlr does. Runs where a PipeWire daemon does and a GPU
//! encodes through Vulkan, and says so where none does.

use std::time::Duration;

use super::{Offer, Stream, pod::POOL};
use crate::{
    frame::DRM_FORMAT_XRGB8888,
    linux::{
        nodes::render_nodes,
        test_screen::{HEIGHT, Producer, WIDTH, pipewire_runs},
        vulkan::{self, TestPicture},
    },
};

#[test]
fn pictures_go_on_coming_while_the_window_holds_two() {
    if !pipewire_runs() {
        eprintln!("no PipeWire daemon: not captured");
        return;
    }
    let found = render_nodes()
        .into_iter()
        .find_map(|node| Some((vulkan::probe(&node).ok()?, node)));
    let Some((encodes, node)) = found else {
        eprintln!("no GPU encodes through Vulkan: not captured");
        return;
    };
    let modifiers = encodes
        .formats
        .iter()
        .find(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
        .map(|(_, modifiers)| modifiers.clone())
        .expect("an 8-bit format to capture");
    let screen = TestPicture::sized(&node, &modifiers, (WIDTH, HEIGHT)).unwrap();
    let offer = Offer {
        formats: encodes.formats,
        camera: None,
    };
    let wait = Duration::from_secs(5);

    let producer = Producer::start(screen.buffer.clone()).unwrap();
    let capture = Stream::connect(None, producer.node, offer.clone()).unwrap();
    let next = || capture.take(wait).expect("a picture");
    let _held = (next(), next());
    assert_eq!(capture.pool(), POOL as usize, "as many as it asks for");
    for _ in 0..5 {
        drop(next());
    }

    let producer = Producer::with_two(screen.buffer.clone()).unwrap();
    let capture = Stream::connect(None, producer.node, offer).unwrap();
    drop(capture.take(wait).expect("a picture"));
    assert_eq!(capture.pool(), 2, "a compositor that has no more");
}
