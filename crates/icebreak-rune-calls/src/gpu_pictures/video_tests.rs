//! A video file keeps its colours in the window. Each file of four flat
//! colours, tagged BT.601, BT.709 or full range, plays through the player on
//! each GPU whose driver `LIBVA_DRIVER_NAME` names, and both its pictures,
//! the CPU's first and then the GPU's as drawn, must be those colours.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool, mpsc},
    time::{Duration, Instant},
};

use icebreak_media::{
    stream_worker::Control,
    video_player::{Playing, VideoGpu, play},
};
use icebreak_media_hw::{
    Direction, VideoCodec,
    linux::{FrameSender, RenderNode, channel, render_nodes},
};
use icebreak_model::frames::Frames;
use icebreak_rune_kit::ui::call_video::GpuStream;

use super::colour_tests::{at, device, draw, vendor};
use super::show;

/// Red, green, blue and grey, by the quarter of the picture they fill.
const COLOURS: [(u32, u32, [u8; 3]); 4] = [
    (80, 45, [192, 0, 0]),
    (240, 45, [0, 192, 0]),
    (80, 135, [0, 0, 192]),
    (240, 135, [128, 128, 128]),
];

fn close(colour: [u8; 3], wanted: [u8; 3], by: u8) -> bool {
    colour.iter().zip(wanted).all(|(&c, w)| c.abs_diff(w) <= by)
}

/// Plays `name` on the GPU at `node` until a picture of the GPU's is drawn,
/// and checks the colours of both decoders' pictures.
fn keeps_colours(node: &RenderNode, name: &str, device: &(rune::gpu::Device, rune::gpu::Queue)) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testing/fixtures")
        .join(name);
    let size = std::fs::metadata(&path).unwrap().len();
    let (frames, writer) = Frames::shared(320, 180, None).unwrap();
    let (receiver, worker_end) = channel::pair().unwrap();
    frames.set_gpu(receiver);
    let (controls, received) = mpsc::channel();
    controls
        .send(Control::Downloaded { size: Some(size) })
        .unwrap();
    // Held still, so it can't end before the GPU opens.
    controls.send(Control::Pause).unwrap();
    let job = Playing {
        path,
        size: Some(size),
        width: 320,
        height: 180,
        sound: false,
        audio: false,
        speakers: None,
        volume: 1.0,
        gpu: Some(VideoGpu {
            node: node.clone(),
            importable: Vec::new(),
            sender: FrameSender::new(worker_end),
        }),
    };
    let stop = Arc::new(AtomicBool::new(false));
    let player = {
        let stop = stop.clone();
        std::thread::spawn(move || play(job, writer, received, &stop, &mut |_| {}))
    };
    let mut stream = GpuStream::default();
    let (mut cpu, mut gpu) = (false, false);
    let mut moved = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !(cpu && gpu) {
        assert!(Instant::now() < deadline, "{name}: cpu {cpu}, gpu {gpu}");
        cpu |= frames
            .take(|width, height, pixels| {
                assert_eq!((width, height), (320, 180));
                for (x, y, wanted) in COLOURS {
                    let start = ((y * width + x) * 4) as usize;
                    let colour = [pixels[start], pixels[start + 1], pixels[start + 2]];
                    // libyuv is coarser than the shader: it caps BT.709's
                    // blue gain at 2.
                    assert!(
                        close(colour, wanted, 12),
                        "{name} on the CPU: {colour:?} for {wanted:?}"
                    );
                }
            })
            .is_some();
        if let Some(picture) = frames.take_gpu() {
            assert!(show(picture, &mut stream), "{name} on {}", node.label());
            let pixels = draw(&device.0, &device.1, &stream, 180);
            for (x, y, wanted) in COLOURS {
                let colour = at(&pixels, x, y);
                assert!(
                    close(colour, wanted, 5),
                    "{name} on {}: {colour:?} for {wanted:?}",
                    node.label()
                );
            }
            gpu = true;
        }
        // A move has the decoder, which rests while its queue is full, read
        // on: the GPU takes over at the keyframe it lands on.
        if !gpu && moved.elapsed() > Duration::from_millis(200) {
            moved = Instant::now();
            controls.send(Control::Seek(400)).unwrap();
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    player.join().unwrap().unwrap();
}

#[test]
fn a_video_file_keeps_its_colours() {
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    for node in render_nodes() {
        let Some(driver) = node.va_driver() else {
            continue;
        };
        if named.as_deref() != Some(driver) {
            continue;
        }
        if !icebreak_media_hw::probe(&node, &[]).has(VideoCodec::H264, Direction::Decode) {
            eprintln!("{}: decodes no H264", node.label());
            continue;
        }
        let Some(device) = vendor(driver).and_then(device) else {
            eprintln!("{}: no Vulkan device", node.label());
            continue;
        };
        for name in [
            "video-colours-bt601.mp4",
            "video-colours-bt709.mp4",
            "video-colours-full.mp4",
        ] {
            keeps_colours(&node, name, &device);
            eprintln!("{}: {name} keeps its colours", node.label());
        }
    }
}
