//! Sharing on the GPU, with the test screen's PipeWire source in place of
//! the portal: the share reports the screen's size, and the window gets its
//! DMA-BUF to preview. Passes without testing where no GPU encodes a share
//! or no PipeWire runs.

use icebreak_media_hw::{
    frame::DRM_FORMAT_XRGB8888,
    linux::{
        FrameSender, channel,
        screencast::{Offer, Stream},
        share,
        test_screen::{self, HEIGHT, Producer, WIDTH},
        vulkan::TestPicture,
    },
};

use std::sync::mpsc as channel_sender;

use super::*;
use crate::stream_worker::gpu_share::{Capture, Casting, GpuShare};

/// A share's sink with nothing to send to yet, its preview in the frames
/// file at `frames`.
fn sink(frames: &std::path::Path) -> (Sink, channel_sender::Sender<Control>) {
    let (controls, received) = channel_sender::channel();
    let sink = Sink {
        writer: Writer::open(frames).unwrap(),
        controls: received,
        server: None,
        sound: StreamAudio::Off,
        audio_error: None,
        video: None,
        bounds: (1920, 1080),
        fps: 30,
        ceiling: Default::default(),
        enhanced_preview: false,
        next_local_preview: None,
        preview_scratch: Vec::new(),
        started: Instant::now(),
        streaming: false,
        preview_due: None,
        thumbnail: None,
        lost: None,
        captured: None,
        left_card: None,
        delivery: None,
        adapter: None,
    };
    (sink, controls)
}

#[test]
fn shares_the_test_screen_on_the_gpu_and_previews_it() {
    let _limit = TimeLimit::new(
        "shares_the_test_screen_on_the_gpu_and_previews_it",
        Duration::from_secs(30),
    );
    let engines = share::engines(None, &[]);
    let Some(engine) = engines.first() else {
        eprintln!("no GPU encodes a share: GPU share not tested");
        return;
    };
    if !test_screen::pipewire_runs() {
        eprintln!("no PipeWire daemon: GPU share not tested");
        return;
    }
    crate::pipewire::ready();
    let modifiers: Vec<u64> = engine
        .formats
        .iter()
        .filter(|(fourcc, _)| *fourcc == DRM_FORMAT_XRGB8888)
        .flat_map(|(_, modifiers)| modifiers.iter().copied())
        .collect();
    let screen = TestPicture::sized(&engine.node, &modifiers, (WIDTH, HEIGHT)).unwrap();
    let offer = Offer {
        formats: engine.formats.clone(),
        camera: None,
    };
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let (window, worker_end) = channel::pair().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (reports, reported) = channel_sender::channel();
    let sharing = std::thread::spawn({
        let (stop, path) = (stop.clone(), frames.path().unwrap());
        move || {
            let modifier = screen.buffer.modifier();
            let producer = Producer::start(screen.buffer.clone()).unwrap();
            let casting = Casting {
                capture: Capture::PipeWire(Stream::connect(None, producer.node, offer).unwrap()),
                _portal: None,
                what: "screen",
                title: None,
            };
            let (sink, _controls) = sink(&path);
            let preview = (
                FrameSender::new(worker_end),
                vec![(DRM_FORMAT_XRGB8888, modifier)],
            );
            GpuShare::new(Vec::new(), sink, Some(preview)).run(
                casting,
                true,
                &stop,
                &mut |report| {
                    let _ = reports.send(report);
                },
            )
        }
    });
    let wait = Duration::from_secs(5);
    assert_eq!(
        reported.recv_timeout(wait).unwrap(),
        Report::Sharing {
            width: WIDTH,
            height: HEIGHT
        }
    );
    assert_eq!(
        reported.recv_timeout(wait).unwrap(),
        Report::SourceSize {
            width: WIDTH,
            height: HEIGHT
        }
    );
    let next = || {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(frame) = window.take().unwrap() {
                break frame;
            }
            assert!(Instant::now() < deadline, "the preview froze");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    // The window draws from a picture until the next takes its place.
    let mut shown = next();
    for _ in 0..12 {
        assert_eq!(
            (shown.buffer.fourcc, shown.buffer.width, shown.buffer.height),
            (DRM_FORMAT_XRGB8888, WIDTH, HEIGHT)
        );
        let newer = next();
        drop(std::mem::replace(&mut shown, newer));
    }
    drop(shown);
    stop.store(true, Ordering::Relaxed);
    sharing.join().unwrap().unwrap();
}

/// A share of the test pattern camera, switched to a camera's PipeWire
/// node, goes on with the camera's pictures in the same GPU share.
#[test]
fn the_test_pattern_camera_switched_to_a_camera_goes_on() {
    let _limit = TimeLimit::new(
        "the_test_pattern_camera_switched_to_a_camera_goes_on",
        Duration::from_secs(30),
    );
    if !test_screen::pipewire_runs() {
        eprintln!("no PipeWire daemon: the switch not tested");
        return;
    }
    if icebreak_media_hw::linux::share::engines(None, &[]).is_empty() {
        eprintln!("no GPU encodes a share: the switch not tested");
        return;
    }
    crate::pipewire::ready();
    // SAFETY: tests that read this variable all set it the same way.
    unsafe { std::env::set_var("ICEBREAK_CAMERA_TEST_PATTERN", "1") };
    let filming =
        test_screen::TestCamera::start(icebreak_media_hw::frame::DRM_FORMAT_YUYV, (WIDTH, HEIGHT))
            .unwrap();
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let job = Job::Share {
        audio: StreamAudio::Off,
        source: Source::Camera(crate::camera::TEST_PATTERN.into()),
        hide_cursor: true,
        frames: frames.path().unwrap(),
        width: 1920,
        height: 1080,
        fps: 30,
        ceiling: Default::default(),
        effort: Effort::Light,
        hardware: true,
        enhanced_preview: false,
        gpu: None,
        engines: None,
    };
    let (input, mut feed) = std::io::pipe().unwrap();
    writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
    let (sender, reports) = channel_sender::channel();
    let serving = std::thread::spawn(move || {
        serve(Box::new(BufReader::new(input)), &mut |report| {
            sender.send(report).unwrap();
        });
    });
    let wait = Duration::from_secs(5);
    let until = |wanted: Report| loop {
        let report = reports.recv_timeout(wait).unwrap();
        assert!(!matches!(report, Report::Ended { .. }), "{report:?}");
        if report == wanted {
            break;
        }
    };
    until(Report::Sharing {
        width: 640,
        height: 360,
    });
    let switch = Control::Switch(Source::Camera(filming.id.clone()));
    writeln!(feed, "{}", serde_json::to_string(&switch).unwrap()).unwrap();
    until(Report::Sharing {
        width: WIDTH,
        height: HEIGHT,
    });
    writeln!(feed, "stop").unwrap();
    serving.join().unwrap();
    let ended = reports.iter().last();
    assert_eq!(ended, Some(Report::Ended { error: None }));
}

/// An X11 screen, outside Wayland, shares on the GPU from the pictures
/// MIT-SHM gives: the share reports the screen's size, and the window
/// that previews it a picture. Passes without testing where there's no
/// Xvfb or no GPU encodes a share.
#[test]
fn shares_an_x11_screen_on_the_gpu() {
    use icebreak_media_hw::linux::x11::{
        Target, X11Capture, screens,
        test_server::{Xvfb, show_window},
    };
    let _limit = TimeLimit::new("shares_an_x11_screen_on_the_gpu", Duration::from_secs(30));
    let Some(xvfb) = Xvfb::start() else {
        eprintln!("no Xvfb: an X11 share not tested");
        return;
    };
    let engines = icebreak_media_hw::linux::share::engines(None, &[]);
    if engines.is_empty() {
        eprintln!("no GPU encodes a share: an X11 share not tested");
        return;
    }
    let display = Some(xvfb.display.as_str());
    let _shown = show_window(&xvfb.display, "Shared");
    let screen = screens(display).unwrap()[0].id;
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let (reports, reported) = channel_sender::channel();
    let casting = Casting {
        capture: Capture::X11(Box::new(
            X11Capture::open(display, Target::Screen(screen), true).unwrap(),
        )),
        _portal: None,
        what: "screen",
        title: Some("Entire screen".into()),
    };
    let sharing = std::thread::spawn({
        let (stop, path) = (stop.clone(), frames.path().unwrap());
        move || {
            let (sink, _controls) = sink(&path);
            GpuShare::new(engines, sink, None).run(casting, true, &stop, &mut |report| {
                let _ = reports.send(report);
            })
        }
    });
    let wait = Duration::from_secs(5);
    let size = |width, height| {
        [
            Report::Sharing { width, height },
            Report::SourceSize { width, height },
        ]
    };
    let [sharing_size, source_size] = size(320, 240);
    assert_eq!(reported.recv_timeout(wait).unwrap(), sharing_size);
    assert_eq!(reported.recv_timeout(wait).unwrap(), source_size);
    assert_eq!(
        reported.recv_timeout(wait).unwrap(),
        Report::SourceTitle("Entire screen".into())
    );
    stop.store(true, Ordering::Relaxed);
    sharing.join().unwrap().unwrap();
}
