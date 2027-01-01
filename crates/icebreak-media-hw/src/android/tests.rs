//! The recordings decoded on an Android device or emulator. The emulator has
//! software decoders only, so these take [`Choice::Software`], which the app
//! never does outside its test build.

use std::time::Duration;

use super::*;
use crate::{GpuFrame, HwDecoder, VideoCodec, color::Color, fixtures::units, frame::Orientation};

/// Each codec's 320×180 recording, built into the test: the device has no
/// copy of the repository.
const RECORDINGS: [(VideoCodec, &[u8]); 5] = [
    (
        VideoCodec::H264,
        include_bytes!("../../../../testing/fixtures/stream-h264.h264"),
    ),
    (
        VideoCodec::H265,
        include_bytes!("../../../../testing/fixtures/stream-h265.h265"),
    ),
    (
        VideoCodec::Av1,
        include_bytes!("../../../../testing/fixtures/stream-av1.obu"),
    ),
    (
        VideoCodec::Vp9,
        include_bytes!("../../../../testing/fixtures/stream-vp9.ivf"),
    ),
    (
        VideoCodec::Vp8,
        include_bytes!("../../../../testing/fixtures/stream-vp8.ivf"),
    ),
];

fn setup(codec: VideoCodec) -> VideoSetup {
    VideoSetup {
        codec,
        // A guess, as a stream's: the decoder takes the bitstream's size.
        width: 1280,
        height: 720,
        config: vec![],
        largest: None,
        color: Default::default(),
        live: true,
        choice: Choice::Software,
    }
}

#[test]
fn decodes_each_recording_into_hardware_buffers() {
    let decodes = capabilities(Choice::Software);
    assert!(decodes.h264.decode && decodes.vp9.decode && decodes.vp8.decode);
    for (codec, recording) in RECORDINGS {
        if !decodes.support(codec).decode {
            println!("{codec:?}: this device has no decoder");
            continue;
        }
        let mut decoder = VideoDecoder::new(&setup(codec)).unwrap();
        let units = units(codec, recording);
        let (mut pictures, mut shown) = (0, None);
        for unit in &units {
            if let Some(decoded) = decoder.decode(unit, Orientation::default()).unwrap() {
                assert_eq!((decoded.width, decoded.height), (320, 180), "{codec:?}");
                pictures += 1;
                // Held until the next: the decoder gets it back then.
                shown = Some(decoded);
            }
        }
        // All but what the decoder still holds back.
        assert!(
            pictures >= units.len() / 2,
            "{codec:?}: {pictures} pictures of {}",
            units.len()
        );
        let Some(GpuFrame::HardwareBuffer(picture)) = shown.map(|decoded| decoded.frame) else {
            panic!("{codec:?}: no picture");
        };
        assert_eq!(picture.color, Color::BT601, "a stream in 8-bit SDR");
        assert!(picture.coded[0] >= 320 && picture.coded[1] >= 180);
        println!(
            "{codec:?}: {pictures} pictures of {}, buffers {:?}, crop {:?}",
            units.len(),
            picture.coded,
            picture.crop
        );
        // It outlives its decoder, as the last picture on screen does.
        drop(decoder);
        assert_eq!(picture.buffer.describe().width, picture.coded[0]);
    }
}

#[test]
fn gives_frames_out_at_their_times_and_again_after_a_flush() {
    let (codec, recording) = RECORDINGS[0];
    let mut decoder = VideoDecoder::new(&VideoSetup {
        width: 320,
        height: 180,
        live: false,
        ..setup(codec)
    })
    .unwrap();
    let units = units(codec, recording);
    let wait = Duration::from_millis(100);
    let run = |decoder: &mut VideoDecoder| {
        let (mut next, mut ended, mut kept, mut skipped) = (0, false, vec![], 0);
        for _ in 0..1000 {
            if next < units.len() {
                let time = next as i64 * 40_000;
                if decoder.input(units[next], time, wait).unwrap() {
                    next += 1;
                }
            } else if !ended {
                ended = decoder.end().unwrap();
            }
            // Only the second half is wanted, as after a seek into it.
            let half = units.len() as i64 / 2 * 40_000;
            match decoder
                .output(wait, Orientation::default(), |time| time >= half)
                .unwrap()
            {
                Output::Picture(_, time) => kept.push(time),
                Output::Skipped(_) => skipped += 1,
                Output::End => return (kept, skipped),
                Output::Nothing => {}
            }
        }
        panic!("the decoder never ended");
    };
    let first = run(&mut decoder);
    assert_eq!(first.0.len() + first.1, units.len(), "every frame came out");
    assert!(first.0.is_sorted() && !first.0.is_empty() && first.1 > 0);
    decoder.flush().unwrap();
    assert_eq!(run(&mut decoder), first, "again from the start");
}

/// The emulator's encoder draws from a surface, starts on a keyframe with its
/// parameter sets, gives another when asked, and its pictures decode.
#[test]
fn encodes_what_is_drawn_on_its_surface() {
    assert!(capabilities(Choice::Software).h264.encode);
    const SCREEN: (u32, u32) = (320, 640);
    let mut encoder = SurfaceEncoder::new(&SurfaceSetup {
        codec: VideoCodec::H264,
        width: SCREEN.0,
        height: SCREEN.1,
        fps: 30,
        kbps: 1000,
        choice: Choice::Software,
    })
    .unwrap();
    // Its own format is one the processor can't write.
    let format = ndk::hardware_buffer_format::HardwareBufferFormat::R8G8B8A8_UNORM;
    encoder
        .surface()
        .set_buffers_geometry(0, 0, Some(format))
        .unwrap();
    let mut frames: Vec<(Vec<u8>, bool)> = vec![];
    for shade in 0..20u8 {
        if shade == 10 {
            encoder.ask_keyframe().unwrap();
            encoder.set_bitrate(500).unwrap();
        }
        {
            let mut picture = encoder.surface().lock(None).unwrap();
            for line in picture.lines().expect("a format of whole bytes") {
                line.fill(std::mem::MaybeUninit::new(shade * 10));
            }
        }
        let frame = encoder
            .next(Duration::from_millis(500), |parts, keyframe| {
                (parts.concat(), keyframe)
            })
            .unwrap();
        frames.extend(frame);
    }
    assert!(frames.len() >= 15, "{} frames of 20", frames.len());
    assert!(frames[0].1, "the first is a keyframe");
    // 7: the sequence's parameters.
    assert_eq!(frames[0].0[4] & 0x1f, 7);
    assert!(frames[1..].iter().any(|(_, keyframe)| *keyframe));
    let mut decoder = VideoDecoder::new(&setup(VideoCodec::H264)).unwrap();
    let shown = frames
        .iter()
        .filter_map(|(frame, _)| decoder.decode(frame, Orientation::default()).unwrap())
        .inspect(|picture| assert_eq!((picture.width, picture.height), SCREEN))
        .count();
    assert!(shown >= frames.len() / 2, "{shown} pictures");
}
