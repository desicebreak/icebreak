//! Video files decoded on each GPU whose driver `LIBVA_DRIVER_NAME` names,
//! held against the CPU's decode of them and, for the pictures, FFmpeg's.
//! Each test passes untested on a machine without such a GPU.

use std::{io::Cursor, process::Command};

use icebreak_media_hw::{
    VideoCodec,
    frame::Orientation,
    linux::{RenderNode, render_nodes},
};

use super::*;
use crate::video::Video;

/// Each file the CPU or a GPU plays: its codec and depth, and the hash of
/// its last picture's planes as FFmpeg's software decoders give them
/// (`hash_of`).
const FILES: &[(&str, VideoCodec, u8, u64)] = &[
    ("video-aac.mp4", VideoCodec::H264, 8, 0xcf0bfe9c4894c4ea),
    ("video-clip.mp4", VideoCodec::H264, 8, 0x4c1e14bec6c7b4f1),
    (
        "video-fragmented.mp4",
        VideoCodec::H264,
        8,
        0xcf0bfe9c4894c4ea,
    ),
    (
        "video-rotate-90.mp4",
        VideoCodec::H264,
        8,
        0xcf0bfe9c4894c4ea,
    ),
    (
        "video-h264-reordered.mp4",
        VideoCodec::H264,
        8,
        0x77b5b6e8d9c00ef6,
    ),
    (
        "video-h264-keyframes.mp4",
        VideoCodec::H264,
        8,
        0x9045ed0514f8aff1,
    ),
    (
        "video-hevc-reordered.mp4",
        VideoCodec::H265,
        8,
        0xaf45e606beaf370e,
    ),
    (
        "video-hevc-10bit-reordered.mp4",
        VideoCodec::H265,
        10,
        0x8a701aa6ae0ed1e9,
    ),
    (
        "video-hevc-opus.mp4",
        VideoCodec::H265,
        8,
        0x9fec9b56968fe972,
    ),
    ("video-av1.mp4", VideoCodec::Av1, 8, 0x04537f12371f4160),
    ("video-opus.webm", VideoCodec::Vp9, 8, 0xcd36d1f8e6307c09),
    ("video-vp8.webm", VideoCodec::Vp8, 8, 0x95a23ae1e83a4517),
];

fn file(name: &str) -> Vec<u8> {
    let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testing/fixtures");
    std::fs::read(std::path::Path::new(fixtures).join(name)).unwrap()
}

/// Runs the test called `name` on each GPU the session names a driver for,
/// in a process of its own: NVIDIA's driver, loaded beside the GPU encoders'
/// tests, deadlocks them.
fn alone(name: &str, test: fn(&RenderNode)) {
    const ALONE: &str = "ICEBREAK_TEST_ALONE";
    if std::env::var_os(ALONE).is_none() {
        let module = module_path!().split_once("::").unwrap().1;
        let status = Command::new(std::env::current_exe().unwrap())
            .args([&format!("{module}::{name}"), "--exact", "--nocapture"])
            .env(ALONE, "1")
            .status()
            .unwrap();
        assert!(status.success(), "{name} failed in its own process");
        return;
    }
    let named = std::env::var("LIBVA_DRIVER_NAME").ok();
    for node in render_nodes() {
        if node.va_driver() == named.as_deref() && Warmed::open(node.clone(), Vec::new()).is_ok() {
            eprintln!("{name} on {}", node.label());
            test(&node);
        }
    }
}

/// A picture as [`Pictures`] gave it, with its planes' hash where the GPU
/// made it.
#[derive(Clone, Copy, Debug)]
struct Shown {
    time: u64,
    hash: Option<u64>,
    orientation: Orientation,
}

/// What a video gave: its pictures, and its sound's times.
#[derive(Debug, Default)]
struct Played {
    pictures: Vec<Shown>,
    sound: Vec<u64>,
}

impl Played {
    fn times(&self) -> Vec<u64> {
        self.pictures.iter().map(|picture| picture.time).collect()
    }

    fn on_gpu(&self) -> usize {
        self.pictures.iter().filter(|p| p.hash.is_some()).count()
    }
}

/// The video in `bytes`, to decode on the GPU at `node` where it can, taking
/// pictures the window imports in `importable` formats.
fn on_gpu(node: &RenderNode, bytes: Vec<u8>, importable: Vec<(u32, u64)>) -> Pictures<'static> {
    let video = Video::open_for_gpu(Cursor::new(bytes), true).expect("a video");
    let mut pictures = Pictures::new(video);
    // Open already, so the GPU takes over after the CPU's first picture.
    let (open, mut warming) = warm(node.clone(), importable);
    warming.start();
    open();
    pictures.use_gpu(Gpu::new(warming));
    pictures
}

/// Reads up to `count` more pictures, and the sound before them, into
/// `played`; false at the end.
fn read(pictures: &mut Pictures<'_>, played: &mut Played, count: usize) -> Result<bool> {
    let mut read = 0;
    while read < count {
        match pictures.next()? {
            Step::Picture { time, gpu } => {
                let after = played.pictures.last().map_or(0, |last| last.time + 40);
                let decoder = || pictures.gpu.as_ref().and_then(|gpu| gpu.decoder.as_ref());
                played.pictures.push(Shown {
                    time: time.unwrap_or(after),
                    hash: gpu.as_ref().map(|frame| decoder().unwrap().hash_of(frame)),
                    orientation: gpu.map_or_else(Orientation::default, |frame| frame.orientation),
                });
                read += 1;
            }
            Step::Sound(time) => played.sound.extend(time),
            Step::Held => bail!("nothing holds pictures here"),
            Step::End => return Ok(false),
        }
    }
    Ok(true)
}

fn play(pictures: &mut Pictures<'_>) -> Result<Played> {
    let mut played = Played::default();
    read(pictures, &mut played, usize::MAX)?;
    Ok(played)
}

/// The video as the CPU alone plays it; none for a codec it can't.
fn on_cpu(name: &str) -> Option<Played> {
    let video = Video::open(Cursor::new(file(name)), true)?;
    Some(play(&mut Pictures::new(video)).unwrap())
}

/// The times of `name`'s pictures: the CPU's, or those of the two seconds at
/// 25 a second the files it can't read are.
fn times(name: &str) -> Vec<u64> {
    on_cpu(name).map_or_else(|| (0..50).map(|n| n * 40).collect(), |cpu| cpu.times())
}

/// Whether the GPU decodes `name`, a file in `codec` at `depth` bits.
fn decodes(node: &RenderNode, name: &str, codec: VideoCodec, depth: u8) -> bool {
    // NVIDIA's HEVC decoder takes nothing under 144 pixels high.
    if name == "video-hevc-opus.mp4" && node.va_driver() == Some("nvidia") {
        return false;
    }
    let warmed = Warmed::open(node.clone(), Vec::new()).unwrap();
    takes(warmed.capabilities(), Decodable { codec, depth })
}

#[test]
fn decodes_files_as_the_cpu_does() {
    alone("decodes_files_as_the_cpu_does", |node| {
        for &(name, codec, depth, last) in FILES {
            let cpu = on_cpu(name);
            let mut pictures = on_gpu(node, file(name), Vec::new());
            let played = play(&mut pictures);
            if !decodes(node, name, codec, depth) {
                eprintln!("  {name}: {codec:?} at {depth} bits stays on the CPU");
                match (cpu, played) {
                    (Some(cpu), Ok(played)) => {
                        assert_eq!(played.times(), cpu.times(), "{name}");
                        assert_eq!(played.on_gpu(), 0, "{name}");
                    }
                    (None, Err(_)) => assert!(pictures.stranded(), "{name}"),
                    (cpu, played) => panic!("{name}: {:?} {played:?}", cpu.is_some()),
                }
                continue;
            }
            let played = played.unwrap_or_else(|error| panic!("{name}: {error:#}"));
            assert_eq!(played.times(), times(name), "{name}");
            // All but the picture the CPU showed while the GPU took over.
            let cpus = usize::from(cpu.is_some());
            assert_eq!(played.on_gpu(), played.pictures.len() - cpus, "{name}");
            assert_eq!(played.pictures.last().unwrap().hash, Some(last), "{name}");
            if let Some(cpu) = cpu {
                assert_eq!(played.sound, cpu.sound, "{name}");
            }
            // Its matrix turns it a quarter counterclockwise.
            let turns = if name == "video-rotate-90.mp4" { 3 } else { 0 };
            assert_eq!(played.pictures[1].orientation.turns, turns, "{name}");
        }
    });
}

#[test]
fn opens_the_driver_after_the_first_picture() {
    alone("opens_the_driver_after_the_first_picture", |node| {
        // Never run: only asked to.
        let (_open, warming) = warm(node.clone(), Vec::new());
        let bytes = file("video-h264-reordered.mp4");
        let video = Video::open_for_gpu(Cursor::new(bytes), true).expect("a video");
        let mut pictures = Pictures::new(video);
        pictures.use_gpu(Gpu::new(warming));
        let asked = |pictures: &Pictures<'_>| {
            let warming = pictures.gpu.as_ref().and_then(|gpu| gpu.warming.as_ref());
            warming.unwrap().start.is_none()
        };
        while !matches!(pictures.next().unwrap(), Step::Picture { .. }) {}
        assert!(!asked(&pictures));
        pictures.next().unwrap();
        assert!(asked(&pictures));
    });
}

#[test]
fn takes_over_at_a_keyframe() {
    alone("takes_over_at_a_keyframe", |node| {
        if !decodes(node, "", VideoCodec::H264, 8) {
            return;
        }
        // A long way from a keyframe: on from the next, every 12 pictures
        // here, and never in a file with one.
        for (name, first) in [
            ("video-h264-keyframes.mp4", Some(12)),
            ("video-h264-reordered.mp4", None),
        ] {
            let cpu = on_cpu(name).unwrap();
            let mut pictures = on_gpu(node, file(name), Vec::new());
            pictures.gpu.as_mut().unwrap().catch_up = 0;
            let played = play(&mut pictures).unwrap();
            assert_eq!(played.times(), cpu.times(), "{name}");
            assert_eq!(played.sound, cpu.sound, "{name}");
            let taken = played.pictures.iter().position(|p| p.hash.is_some());
            assert_eq!(taken, first, "{name}");
        }
    });
}

#[test]
fn moves_to_the_same_pictures() {
    alone("moves_to_the_same_pictures", |node| {
        for &(name, codec, depth, _) in FILES {
            if !decodes(node, name, codec, depth) {
                continue;
            }
            let straight = play(&mut on_gpu(node, file(name), Vec::new())).unwrap();
            let mut pictures = on_gpu(node, file(name), Vec::new());
            read(&mut pictures, &mut Played::default(), 7).unwrap();
            // On, back, and to the end.
            for to in [1000, 200, 1900] {
                pictures.seek(to).unwrap();
                let mut moved = play(&mut pictures).unwrap();
                moved.pictures.retain(|picture| picture.time >= to);
                let wanted: Vec<_> = straight.pictures.iter().filter(|p| p.time >= to).collect();
                let times: Vec<_> = wanted.iter().map(|p| p.time).collect();
                assert_eq!(moved.times(), times, "{name} at {to}");
                for (moved, straight) in moved.pictures.iter().zip(wanted) {
                    // The first of all is the CPU's in the straight run.
                    if straight.hash.is_some() {
                        assert_eq!(moved.hash, straight.hash, "{name} at {}", moved.time);
                    }
                }
            }
        }
    });
}

#[test]
fn takes_up_the_pictures_again_without_repeating_sound() {
    alone(
        "takes_up_the_pictures_again_without_repeating_sound",
        |node| {
            let name = "video-aac.mp4";
            let cpu = on_cpu(name).unwrap();
            let mut pictures = on_gpu(node, file(name), Vec::new());
            let mut played = Played::default();
            read(&mut pictures, &mut played, 5).unwrap();
            pictures.leave_out();
            for _ in 0..20 {
                match pictures.next_sound().unwrap() {
                    Step::Sound(time) => played.sound.extend(time),
                    _ => break,
                }
            }
            let shown = played.pictures.len();
            pictures.resume(1200).unwrap();
            read(&mut pictures, &mut played, usize::MAX).unwrap();
            assert_eq!(played.sound, cpu.sound);
            let after: Vec<_> = cpu.times().into_iter().filter(|&t| t >= 1200).collect();
            assert_eq!(played.times()[shown..], after);
        },
    );
}

#[test]
fn hands_back_to_the_cpu_when_the_gpu_fails() {
    alone("hands_back_to_the_cpu_when_the_gpu_fails", |node| {
        let name = "video-h264-keyframes.mp4";
        if !decodes(node, name, VideoCodec::H264, 8) {
            return;
        }
        let cpu = on_cpu(name).unwrap();
        for after in [0, 1, 17] {
            let mut pictures = on_gpu(node, file(name), Vec::new());
            pictures.gpu.as_mut().unwrap().fail_after = Some(after);
            let played = play(&mut pictures).unwrap();
            // Without a break.
            assert_eq!(played.times(), cpu.times(), "failing after {after}");
            assert_eq!(played.sound, cpu.sound, "failing after {after}");
            // The GPU's first repeats the CPU's, and is left out.
            assert_eq!(played.on_gpu(), after.saturating_sub(1) as usize);
            assert!(!pictures.on_gpu() && !pictures.stranded());
        }
    });
}

#[test]
fn leaves_the_cpu_what_the_gpu_cannot_show() {
    alone("leaves_the_cpu_what_the_gpu_cannot_show", |node| {
        // 4:4:4, 4:2:2, 10-bit H264 and transparency.
        for name in [
            "gif-h264-444.mp4",
            "gif-h264-422.mp4",
            "gif-h264-10bit.mp4",
            "gif-vp9-alpha.webm",
        ] {
            let cpu = on_cpu(name).unwrap();
            let mut pictures = on_gpu(node, file(name), Vec::new());
            let played = play(&mut pictures).unwrap();
            assert_eq!(played.times(), cpu.times(), "{name}");
            assert_eq!(played.on_gpu(), 0, "{name}");
        }
        // A window that imports none of the GPU's layouts.
        let cpu = on_cpu("video-aac.mp4").unwrap();
        let mut pictures = on_gpu(node, file("video-aac.mp4"), vec![(0, 0)]);
        let played = play(&mut pictures).unwrap();
        assert_eq!(played.times(), cpu.times());
        assert_eq!(played.on_gpu(), 0);
    });
}

#[test]
fn ends_a_broken_file() {
    alone("ends_a_broken_file", |node| {
        for name in ["video-h264-reordered.mp4", "video-hevc-reordered.mp4"] {
            let whole = file(name);
            let mut cut = whole.clone();
            cut.truncate(whole.len() * 3 / 5);
            let mut garbled = whole.clone();
            for byte in garbled[whole.len() / 3..whole.len() / 2].iter_mut() {
                *byte = byte.wrapping_mul(31).wrapping_add(7);
            }
            for bytes in [cut, garbled] {
                if Video::open_for_gpu(Cursor::new(bytes.clone()), true).is_none() {
                    continue;
                }
                let mut pictures = on_gpu(node, bytes, Vec::new());
                // An end or an error, either way: no crash and no hang.
                let played = play(&mut pictures);
                assert!(played.map_or(true, |played| played.pictures.len() <= 50));
            }
        }
    });
}
