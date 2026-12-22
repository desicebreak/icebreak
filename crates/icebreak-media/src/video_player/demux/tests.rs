use std::io::Cursor;

use super::*;

fn file(name: &str) -> (Box<dyn Demux>, Tracks) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testing/fixtures")
        .join(name);
    open(Cursor::new(std::fs::read(path).unwrap())).unwrap()
}

/// Each track's packet count, and whether the video's all start with a start
/// code.
fn read(demux: &mut dyn Demux) -> (usize, usize, bool) {
    let (mut video, mut audio, mut coded) = (0, 0, true);
    while let Some(packet) = demux.next().unwrap() {
        assert!(!packet.data.is_empty());
        if packet.video {
            video += 1;
            coded &= packet.data.starts_with(&START_CODE);
        } else {
            audio += 1;
        }
    }
    (video, audio, coded)
}

#[test]
fn reads_each_kind_of_file() {
    for (name, codec, mime, rate, annexb) in [
        (
            "video-aac.mp4",
            VideoCodec::H264,
            "audio/mp4a-latm",
            44_100,
            true,
        ),
        (
            "video-fragmented.mp4",
            VideoCodec::H264,
            "audio/mp4a-latm",
            44_100,
            true,
        ),
        (
            "video-hevc-opus.mp4",
            VideoCodec::H265,
            "audio/opus",
            48_000,
            true,
        ),
        (
            "video-opus.webm",
            VideoCodec::Vp9,
            "audio/opus",
            48_000,
            false,
        ),
    ] {
        let (mut demux, tracks) = file(name);
        let video = tracks.video.unwrap();
        assert_eq!(
            (video.codec, video.width, video.height, video.turns),
            (codec, 160, 90, 0),
            "{name}"
        );
        let audio = tracks.audio.unwrap();
        assert_eq!((audio.mime, audio.rate), (mime, rate), "{name}");
        let length = tracks.duration_ms.unwrap();
        assert!(length.abs_diff(2_000) <= 100, "{name} lasts {length} ms");
        let (pictures, sounds, coded) = read(demux.as_mut());
        assert_eq!(pictures, 50, "{name}");
        assert!(sounds >= 80, "{name} has {sounds} packets of sound");
        assert_eq!(coded, annexb, "{name}");
        if annexb {
            assert!(video.config.iter().all(|set| set.starts_with(&START_CODE)));
        }
    }
}

#[test]
fn seeks_to_a_keyframe_at_or_before_a_time() {
    for name in ["video-aac.mp4", "video-fragmented.mp4", "video-opus.webm"] {
        let (mut demux, _) = file(name);
        read(demux.as_mut());
        for time_ms in [1_500, 0, 100, 60_000] {
            demux.seek(time_ms).unwrap();
            let first = std::iter::from_fn(|| demux.next().unwrap())
                .find(|packet| packet.video)
                .unwrap_or_else(|| panic!("{name} at {time_ms} ms has no picture"));
            let at = first.time_us / 1000;
            // A file whose pictures start late gives its first one.
            assert!(
                at <= time_ms.max(80) as i64,
                "{name}: {at} for {time_ms} ms"
            );
        }
    }
}

#[test]
fn turns_a_phones_video_upright() {
    for (name, turns) in [
        ("video-rotate-90.mp4", 3),
        ("video-rotate-180.mp4", 2),
        ("video-rotate-270.mp4", 1),
    ] {
        assert_eq!(file(name).1.video.unwrap().turns, turns, "{name}");
    }
}

#[test]
fn refuses_what_is_no_video() {
    let other = Cursor::new(b"GIF89a, not a video".to_vec());
    assert!(open(other).is_err());
    assert!(start_codes(vec![0, 0, 0, 9, 1], 4).is_err());
    assert!(start_codes(vec![0, 0], 4).is_err());
    assert_eq!(start_codes(vec![0, 1, 7], 2).unwrap(), [0, 0, 0, 1, 7]);
}

/// The fixture's Opus is 7.1: the decoder needs the file's own channel table.
#[test]
fn reads_an_mp4s_opus_header() {
    let audio = file("video-hevc-opus.mp4").1.audio.unwrap();
    assert_eq!(audio.channels, 8);
    let head = &audio.config[0];
    assert!(head.starts_with(b"OpusHead\x01\x08"), "{head:?}");
    // Family, streams, coupled streams and a channel each.
    assert_eq!(head.len(), 19 + 2 + 8);
    assert_eq!(head[18], 1);
}
