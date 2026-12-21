//! A call's share of the test screen, made by Vulkan on a GPU that encodes
//! H264 and shared by a PipeWire source in this process: the call hears its
//! size, gets its frames once it wants them, a keyframe first, and the
//! window a preview read back, as a window that draws on the CPU gets it.
//! Passes without testing where no GPU encodes H264 or no PipeWire runs.

use icebreak_media_hw::{
    VideoCodec,
    frame::DRM_FORMAT_XRGB8888,
    linux::{
        test_screen::{self, Producer},
        vulkan::TestPicture,
    },
};

use super::*;

const SIZE: (u32, u32) = (640, 360);

/// The call's end: it wants frames of `SIZE`, a keyframe first, and keeps
/// whether each it got was one.
#[derive(Clone, Default)]
struct Call(Arc<Mutex<Vec<bool>>>);

impl Destination for Call {
    fn wanted(&mut self, size: (u32, u32)) -> Option<Wanted> {
        (size == SIZE).then(|| Wanted {
            keyframe: lock(&self.0).is_empty(),
            kbps: 800,
        })
    }

    fn send(&mut self, data: &[u8], keyframe: bool, _: Instant) {
        assert!(!data.is_empty());
        lock(&self.0).push(keyframe);
    }
}

#[test]
fn shares_the_test_screen_into_the_call_and_previews_it() {
    if !test_screen::pipewire_runs() {
        eprintln!("no PipeWire daemon: the call's share isn't tested");
        return;
    }
    let engines = share::engines(None, &[]);
    let Some(engine) = engines
        .iter()
        .find(|engine| engine.codecs.contains(&VideoCodec::H264))
    else {
        eprintln!("no GPU encodes H264: the call's share isn't tested");
        return;
    };
    crate::pipewire::ready();
    let modifiers: Vec<u64> = engine
        .formats
        .iter()
        .filter(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
        .flat_map(|(_, modifiers)| modifiers.iter().copied())
        .collect();
    let screen = TestPicture::sized(&engine.node, &modifiers, SIZE).unwrap();
    let producer = Producer::start(screen.buffer.clone()).unwrap();
    let call = Call::default();
    let quality = Quality {
        bounds: (1280, 720),
        fps: 30,
    };
    let (share, frames, mut events) =
        CallShare::start(quality, Pick::Node(producer.node), call.clone()).unwrap();
    assert_eq!(
        events.blocking_recv(),
        Some(Event::Size {
            sent: SIZE,
            source: SIZE
        })
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let preview = loop {
        if let Some(preview) = frames.take(|width, height, rgba| ((width, height), rgba.to_vec())) {
            break preview;
        }
        assert!(Instant::now() < deadline, "the window got no preview");
        std::thread::sleep(Duration::from_millis(10));
    };
    test_screen::assert_quarters_rgba(&preview.1, preview.0, "the preview");
    while lock(&call.0).len() < 5 {
        assert!(Instant::now() < deadline, "the call got too few frames");
        std::thread::sleep(Duration::from_millis(10));
    }
    let sent = lock(&call.0).clone();
    assert!(sent[0], "the first frame is a keyframe: {sent:?}");
    assert!(!sent[1..].iter().all(|&keyframe| keyframe), "{sent:?}");
    drop(share);
    assert_eq!(events.blocking_recv(), Some(Event::Ended(None)));
}
