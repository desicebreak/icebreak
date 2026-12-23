use super::*;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/fixtures")
            .join(name),
    )
    .unwrap()
}

#[test]
fn recognises_video_files() {
    assert!(is_video(b"\0\0\0\x20ftypisom"));
    assert!(is_video(&[0x1a, 0x45, 0xdf, 0xa3, 1]));
    assert!(!is_video(b"GIF89a"));
    assert!(!is_video(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn fits_without_enlarging() {
    assert_eq!(fit(498, 280, 360, 270), (360, 202));
    assert_eq!(fit(100, 50, 360, 270), (100, 50));
}

#[test]
fn decodes_videos_into_animations() {
    // An animated AVIF, as vxtwitter makes of a GIF, is an AV1 video too.
    for name in [
        "gif-h264.mp4",
        "gif-vp9.webm",
        "gif-av1.mp4",
        "gif-animated.avif",
        #[cfg(hevcdec)]
        "gif-hevc-10bit.mp4",
    ] {
        let data = fixture(name);
        let picture =
            crate::decoders::decode_picture(&data, 32, 32).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((picture.width, picture.height), (32, 18), "{name}");
        assert_eq!(
            picture.animation.as_ref().unwrap().delays,
            [100; 10],
            "{name}"
        );
        let frames: Vec<_> = picture.frames().collect();
        assert_eq!(frames.len(), 10, "{name}");
        assert_eq!(frames[0], *picture.rgba, "{name}");
        // The test pattern moves, so the pictures differ.
        assert_ne!(frames[0], frames[5], "{name}");
        assert!(
            picture
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
        );
    }
    assert!(decode_animation(b"\0\0\0\x20ftypisom not really", 32, 32).is_none());
}

#[test]
fn keeps_a_webms_transparency() {
    // The left half of each picture is see-through, the right half solid.
    let data = fixture("gif-vp9-alpha.webm");
    let picture = crate::decoders::decode_picture(&data, 32, 18).unwrap();
    for frame in picture.frames() {
        let alpha = |x: usize, y: usize| frame[(y * 32 + x) * 4 + 3];
        assert!(alpha(4, 9) < 8, "left {}", alpha(4, 9));
        assert!(alpha(28, 9) > 247, "right {}", alpha(28, 9));
    }
}

#[test]
fn applies_video_display_rotation() {
    fn first(video: &mut Video<'_>, width: u32, height: u32) -> Vec<u8> {
        loop {
            if matches!(video.decode().unwrap(), Next::Picture(_)) {
                let mut rgba = vec![0; (width * height * 4) as usize];
                video.picture(&mut rgba, width, height).unwrap();
                return rgba;
            }
        }
    }
    let data = fixture("video-aac.mp4");
    for (width, height) in [(160, 90), (32, 18)] {
        let mut original = Video::open(std::io::Cursor::new(&data), false).unwrap();
        let pixels = first(&mut original, width, height);
        for degrees in [90, 180, 270] {
            let data = fixture(&format!("video-rotate-{degrees}.mp4"));
            let mut video = Video::open(std::io::Cursor::new(&data), true).unwrap();
            let (out_width, out_height) = if degrees == 180 {
                assert_eq!((video.width, video.height), (160, 90));
                (width, height)
            } else {
                assert_eq!((video.width, video.height), (90, 160));
                (height, width)
            };
            assert_eq!(video.sound, Some((44_100, 2)));
            let rotated = first(&mut video, out_width, out_height);
            for y in 0..height {
                for x in 0..width {
                    // The metadata angle is counterclockwise.
                    let (rx, ry) = match degrees {
                        90 => (y, width - 1 - x),
                        180 => (width - 1 - x, height - 1 - y),
                        270 => (height - 1 - y, x),
                        _ => unreachable!(),
                    };
                    let from = ((y * width + x) * 4) as usize;
                    let to = ((ry * out_width + rx) * 4) as usize;
                    assert_eq!(&rotated[to..to + 4], &pixels[from..from + 4]);
                }
            }
            video.seek(0).unwrap();
            assert_eq!(first(&mut video, out_width, out_height), rotated);
        }
    }
}

#[test]
fn shows_deeper_and_less_subsampled_pictures() {
    let frames = |name: &str| -> Vec<Vec<u8>> {
        let data = fixture(name);
        let picture =
            crate::decoders::decode_picture(&data, 32, 32).unwrap_or_else(|| panic!("{name}"));
        assert_eq!((picture.width, picture.height), (32, 18), "{name}");
        picture.frames().collect()
    };
    // At its own size, a picture isn't scaled first.
    let first = |name: &str| -> Vec<u8> {
        let data = fixture(name);
        let mut video = Video::open(std::io::Cursor::new(&data[..]), false).unwrap();
        assert!(
            matches!(video.decode().unwrap(), Next::Picture(_)),
            "{name}"
        );
        let mut rgba = vec![0; 64 * 36 * 4];
        video.picture(&mut rgba, 64, 36).unwrap();
        rgba
    };
    let mean_difference = |a: &[u8], b: &[u8]| -> f64 {
        let sum: u64 = a
            .iter()
            .zip(b)
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        sum as f64 / a.len() as f64
    };
    // Each made from gif-h264.mp4, so it should look the same as the
    // first file named with it, within the difference named. Made 4:2:2
    // or 4:4:4, its colours spread a little, so it's checked against the
    // H264 of its layout, which is checked loosely against the original.
    for (name, like, within) in [
        ("gif-av1-10bit.mp4", "gif-h264.mp4", 3.0),
        ("gif-av1-12bit.mp4", "gif-h264.mp4", 3.0),
        ("gif-vp9-10bit.webm", "gif-h264.mp4", 3.0),
        ("gif-h264-10bit.mp4", "gif-h264.mp4", 3.0),
        #[cfg(hevcdec)]
        ("gif-hevc-10bit.mp4", "gif-h264.mp4", 3.0),
        ("gif-h264-422.mp4", "gif-h264.mp4", 8.0),
        ("gif-h264-444.mp4", "gif-h264.mp4", 12.0),
        ("gif-vp9-422.webm", "gif-h264-422.mp4", 3.0),
        ("gif-av1-422-10bit.mp4", "gif-h264-422.mp4", 3.0),
        ("gif-vp9-444-10bit.webm", "gif-h264-444.mp4", 3.0),
        ("gif-av1-444.mp4", "gif-h264-444.mp4", 3.0),
    ] {
        let (pictures, expected) = (frames(name), frames(like));
        assert_eq!(pictures.len(), expected.len(), "{name}");
        for (picture, expected) in pictures.iter().zip(&expected) {
            let mean = mean_difference(picture, expected);
            assert!(mean < within, "{name}: off by {mean} a channel");
        }
        let mean = mean_difference(&first(name), &first(like));
        assert!(
            mean < within,
            "{name} at its own size: off by {mean} a channel"
        );
    }
}

/// Each picture's and sound's time, to the end, and how many samples
/// of each channel the sound held.
fn timeline(video: &mut Video<'_>) -> (Vec<u64>, Vec<u64>, usize) {
    let (mut pictures, mut sounds, mut samples) = (vec![], vec![], 0);
    let channels = video.sound.map_or(1, |(_, channels)| channels);
    loop {
        match video.decode().unwrap() {
            Next::Picture(time) => {
                let mut rgba = vec![0; 16 * 9 * 4];
                video.picture(&mut rgba, 16, 9).unwrap();
                pictures.push(time.unwrap());
            }
            Next::Sound(time) => {
                sounds.push(time.unwrap());
                samples += video.sound().samples.len() / channels;
            }
            Next::Packet => unreachable!("no GPU asked for packets"),
            Next::End => return (pictures, sounds, samples),
        }
    }
}

#[test]
fn plays_pictures_and_sound_and_moves_back() {
    for (name, rate, channels) in [
        ("video-aac.mp4", 44_100, 2),
        ("video-opus.webm", 48_000, 1),
        #[cfg(hevcdec)]
        ("video-hevc-opus.mp4", 48_000, 8),
    ] {
        let data = fixture(name);
        let mut video = Video::open(std::io::Cursor::new(&data[..]), true).unwrap();
        assert_eq!((video.width, video.height), (160, 90), "{name}");
        assert_eq!(video.sound, Some((rate, channels)), "{name}");
        assert!(
            video
                .duration_ms
                .is_some_and(|ms| (1900..=2100).contains(&ms)),
            "{name}"
        );
        let (pictures, sounds, samples) = timeline(&mut video);
        assert_eq!(pictures.len(), 50, "{name}: 2 s at 25 fps");
        assert!(
            pictures.windows(2).all(|pair| pair[1] - pair[0] == 40),
            "{name}: in order"
        );
        assert!(sounds.windows(2).all(|pair| pair[0] < pair[1]), "{name}");
        let seconds = samples as f64 / f64::from(rate);
        assert!(
            (1.9..2.2).contains(&seconds),
            "{name}: {seconds} s of sound"
        );
        // Back to a second in, from its keyframe, the first.
        video.seek(1000).unwrap();
        let (again, _, _) = timeline(&mut video);
        assert_eq!(again.first(), Some(&0), "{name}: from the keyframe before");
        assert_eq!(again.last(), pictures.last(), "{name}");
    }
    // Without sound asked for, there's none.
    let data = fixture("video-aac.mp4");
    let mut silent = Video::open(std::io::Cursor::new(&data[..]), false).unwrap();
    assert_eq!(silent.sound, None);
    assert_eq!(timeline(&mut silent).1, Vec::<u64>::new());
}

#[test]
fn reads_on_to_sound_keeping_the_pictures() {
    // A second of pictures, then the second's sound.
    let data = fixture("video-fragmented.mp4");
    let mut video = Video::open(std::io::Cursor::new(&data[..]), true).unwrap();
    let (mut sounds, mut samples) = (vec![], 0);
    while let Some(time) = video.decode_sound().unwrap() {
        sounds.push(time.unwrap());
        samples += video.sound().samples.len() / 2;
    }
    assert!(sounds.windows(2).all(|pair| pair[0] < pair[1]));
    let seconds = samples as f64 / 44_100.0;
    assert!((1.9..2.2).contains(&seconds), "{seconds} s of sound");
    // The pictures kept come after, every one, in order.
    let (pictures, later, _) = timeline(&mut video);
    assert_eq!(pictures.len(), 50);
    assert!(pictures.windows(2).all(|pair| pair[1] - pair[0] == 40));
    assert_eq!(later, Vec::<u64>::new());
    // A move lets go of what was kept.
    video.seek(0).unwrap();
    for _ in 0..5 {
        video.decode_sound().unwrap().unwrap();
    }
    video.seek(0).unwrap();
    let (again, _, _) = timeline(&mut video);
    assert_eq!(again, pictures);
    // Without sound, there's none to read on to.
    let mut silent = Video::open(std::io::Cursor::new(&data[..]), false).unwrap();
    assert_eq!(silent.decode_sound().unwrap(), None);
    assert_eq!(timeline(&mut silent).0, pictures);
}
