use icebreak_discord_voice_net::rtp::Orientation;
use icebreak_media_hw::{
    fixtures::units,
    linux::{channel, render_nodes},
};

use super::*;

fn frame(user: u64, codec: Codec, data: &[u8], keyframe: bool) -> VideoFrame {
    VideoFrame {
        user,
        codec,
        data: data.to_vec(),
        keyframe,
        orientation: Orientation::default(),
    }
}

/// Two people's cameras, each the H264 recording, decoded on each GPU whose
/// driver `LIBVA_DRIVER_NAME` names, reach the window as two streams on one
/// socket. Passes untested on a machine without one. NVIDIA's runs only in a
/// worker of its own, as icebreak-discord-voice's camera test does: loaded
/// beside the GPU encoders' tests in this process, its driver deadlocks
/// them.
#[test]
fn each_camera_reaches_the_window_as_its_own_stream() {
    let file = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../testing/fixtures/stream-h264.h264"
    ))
    .unwrap();
    let units = units(icebreak_media_hw::VideoCodec::H264, &file);
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    for node in render_nodes() {
        if node.va_driver().is_none_or(|driver| driver == "nvidia")
            || node.va_driver() != named.as_deref()
        {
            continue;
        }
        let (receiver, worker_end) = channel::pair().unwrap();
        let mut cameras = Cameras::new(Gpu::new(node, &[]), FrameSender::new(worker_end));
        if !cameras.decodes().contains(&Codec::H264) {
            continue;
        }
        let pictures = [receiver.stream(7), receiver.stream(9)];
        let mut reports = vec![];
        let mut shown = [0; 2];
        for (index, unit) in units.iter().enumerate() {
            for ((seen, pictures), user) in shown.iter_mut().zip(&pictures).zip([7, 9]) {
                let sent = frame(user, Codec::H264, unit, index == 0);
                cameras.decode(&sent, &mut |report| reports.push(report));
                if let Some(picture) = pictures.take().unwrap() {
                    assert_eq!((picture.buffer.width, picture.buffer.height), (320, 180));
                    *seen += 1;
                }
            }
        }
        eprintln!(
            "{}: {shown:?} pictures reached the window",
            cameras.decoding[&7].engine()
        );
        assert_eq!(shown, [units.len(); 2], "each camera's every picture");
        assert!(reports.is_empty(), "nothing went wrong: {reports:?}");

        // A camera from a frame that isn't a keyframe waits for one.
        cameras.decode(&frame(11, Codec::H264, units[1], false), &mut |_| {});
        assert!(!cameras.decoding.contains_key(&11));
        // A camera out of sight lets its decoder go; the other goes on.
        cameras.forget(7).unwrap();
        assert!(!cameras.decoding.contains_key(&7));
        cameras.decode(&frame(9, Codec::H264, units[0], true), &mut |_| {});
        assert!(pictures[1].take().unwrap().is_some());
    }
}
