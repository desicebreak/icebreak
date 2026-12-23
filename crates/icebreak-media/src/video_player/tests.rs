use super::{decode::stereo, player, player::Clock};
use std::path::Path;

use super::*;

#[test]
fn resamples_to_48_khz_stereo() {
    let mut resampler = Resampler::new(24_000, 1);
    let first = resampler.run(&[0.0, 1.0, 0.0, -1.0]);
    let second = resampler.run(&[0.0, 1.0]);
    // Twice the frames, but for the last's, each on both sides,
    // continuing across calls.
    assert_eq!((first.len() + second.len()) / 2, 10);
    let left: Vec<f32> = first.iter().chain(&second).step_by(2).copied().collect();
    assert_eq!(left, [0.0, 0.5, 1.0, 0.5, 0.0, -0.5, -1.0, -0.5, 0.0, 0.5]);
    assert_eq!(
        first.iter().step_by(2).collect::<Vec<_>>(),
        first.iter().skip(1).step_by(2).collect::<Vec<_>>()
    );
    let same = Resampler::new(48_000, 2).run(&[0.1, 0.2, 0.3, 0.4]);
    assert_eq!(same, [0.1, 0.2, 0.3, 0.4]);
}

#[test]
fn surround_folds_into_stereo() {
    assert_eq!(stereo(&[0.5]), [0.5, 0.5]);
    assert_eq!(stereo(&[0.1, 0.2]), [0.1, 0.2]);
    let [left, right] = stereo(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    assert!(left > 0.0 && right == 0.0);
}

#[test]
fn the_clock_holds_while_paused() {
    let mut clock = Clock {
        at_ms: 0,
        since: None,
    };
    assert_eq!(clock.now(), 0);
    clock.run(true);
    std::thread::sleep(Duration::from_millis(30));
    clock.run(false);
    let paused = clock.now();
    assert!(paused >= 30);
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(clock.now(), paused);
    clock.set(5_000);
    assert_eq!(clock.now(), 5_000);
}

/// A second of a 440 Hz tone as a 16-bit mono WAV at `rate`.
fn tone_wav(rate: u32) -> Vec<u8> {
    let samples: Vec<i16> = (0..rate)
        .map(|at| {
            let phase = std::f32::consts::TAU * 440.0 * at as f32 / rate as f32;
            (phase.sin() * 8000.0) as i16
        })
        .collect();
    let data = samples.len() as u32 * 2;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    // PCM, one channel, the rate, bytes a second, bytes a frame, bits.
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    wav.extend(samples.iter().flat_map(|sample| sample.to_le_bytes()));
    wav
}

/// A sound file plays with no pictures, its time reported as it goes,
/// and moves as a video does.
#[test]
fn plays_a_sound_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("tone.wav");
    let wav = tone_wav(44_100);
    std::fs::write(&path, &wav).unwrap();
    let frames = icebreak_model::frames::Frames::create(1, 1).unwrap();
    let writer = Writer::open(&frames.path().unwrap()).unwrap();
    let (controls, received) = channel::channel();
    let size = wav.len() as u64;
    controls
        .send(Control::Downloaded { size: Some(size) })
        .unwrap();
    let (reports, reported) = channel::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let job = Playing {
        path,
        size: Some(size),
        width: 1,
        height: 1,
        sound: true,
        audio: true,
        speakers: None,
        volume: 1.0,
        gpu: None,
    };
    let player = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            play(job, writer, received, &stop, &mut |report| {
                let _ = reports.send(report);
            })
        })
    };
    let report = || reported.recv_timeout(Duration::from_secs(5)).unwrap();
    let opened = report();
    assert!(
        matches!(
            opened,
            Report::Opened {
                width: 0,
                height: 0,
                sound: true,
                duration_ms: Some(990..=1010),
            }
        ),
        "{opened:?}"
    );
    let started = Instant::now();
    let mut times = vec![];
    loop {
        match report() {
            Report::Played { time_ms } => times.push(time_ms),
            Report::Finished => break,
            other => panic!("{other:?}"),
        }
    }
    assert!(
        started.elapsed() >= Duration::from_millis(900),
        "it plays in time: {:?}",
        started.elapsed()
    );
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
    assert!(times.len() >= 3, "{times:?}");
    assert!(frames.take_timed(|_, _, _| ()).is_none(), "no pictures");
    // Moved after its end, it plays on from there.
    controls.send(Control::Seek(600)).unwrap();
    controls.send(Control::Play).unwrap();
    let played = loop {
        if let Report::Played { time_ms } = report() {
            break time_ms;
        }
    };
    assert!((600..900).contains(&played), "{played}");
    loop {
        if report() == Report::Finished {
            break;
        }
    }
    stop.store(true, Ordering::Relaxed);
    player.join().unwrap().unwrap();
}

/// Plays a fixture as the worker does, the file arriving after a moment.
#[test]
fn plays_a_video_as_it_downloads() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("video.mp4");
    let video = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testing/fixtures/video-aac.mp4"),
    )
    .unwrap();
    std::fs::write(&path, &video[..video.len() / 2]).unwrap();
    let frames = icebreak_model::frames::Frames::create(160, 90).unwrap();
    let writer = Writer::open(&frames.path().unwrap()).unwrap();
    let (controls, received) = channel::channel();
    controls
        .send(Control::Arrived {
            from: 0,
            to: video.len() as u64 / 2,
            size: None,
        })
        .unwrap();
    let (reports, reported) = channel::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let job = Playing {
        path: path.clone(),
        size: Some(video.len() as u64),
        width: 80,
        height: 80,
        sound: false,
        audio: false,
        speakers: None,
        volume: 1.0,
        gpu: None,
    };
    let player = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            play(job, writer, received, &stop, &mut |report| {
                let _ = reports.send(report);
            })
        })
    };
    let report = || reported.recv_timeout(Duration::from_secs(5)).unwrap();
    // Pictures after the first half wait for the rest of the file.
    let started = Instant::now();
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(&path, &video).unwrap();
    controls
        .send(Control::Downloaded {
            size: Some(video.len() as u64),
        })
        .unwrap();
    assert!(matches!(
        report(),
        Report::Opened {
            width: 160,
            height: 90,
            duration_ms: Some(1900..=2100),
            ..
        }
    ));
    let mut times = vec![];
    while !matches!(reported.try_recv(), Ok(Report::Finished)) {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "it plays to the end"
        );
        if let Some(((width, height), time)) = frames.take_timed(|width, height, _| (width, height))
        {
            assert_eq!((width, height), (80, 45), "fit to the size asked for");
            times.push(time);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // The last picture comes with the end.
    times.extend(frames.take_timed(|_, _, _| ()).map(|(_, time)| time));
    // About two seconds, in order, mostly every picture.
    assert!(
        started.elapsed() >= Duration::from_millis(1900),
        "{:?}",
        started.elapsed()
    );
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
    assert!(
        times.len() > 25 && *times.last().unwrap() >= 1900,
        "{times:?}"
    );

    // Moving while it waits at the end shows the picture there; playing
    // goes on from it.
    controls.send(Control::Seek(1000)).unwrap();
    let shown = || {
        let waiting = Instant::now();
        loop {
            if let Some((_, time)) = frames.take_timed(|_, _, _| ()) {
                return time;
            }
            assert!(
                waiting.elapsed() < Duration::from_secs(5),
                "a picture shows"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    assert_eq!(shown(), 1000);
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        frames.take_timed(|_, _, _| ()).is_none(),
        "paused at the end"
    );
    controls.send(Control::Play).unwrap();
    let mut last = shown();
    assert!(last > 1000);
    // Resizing while it plays, as while dragging the window's edge,
    // doesn't hold it back: pictures go on at the new size.
    let mut times = vec![last];
    for step in 0..20 {
        controls
            .send(Control::Size {
                width: 80 + step % 2 * 20,
                height: 80,
            })
            .unwrap();
        std::thread::sleep(Duration::from_millis(10));
        times.extend(frames.take_timed(|_, _, _| ()).map(|(_, time)| time));
    }
    assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{times:?}");
    assert!(*times.last().unwrap() >= last + 100, "{times:?}");
    last = *times.last().unwrap();
    controls.send(Control::Pause).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    if let Some((_, time)) = frames.take_timed(|_, _, _| ()) {
        last = time;
    }
    std::thread::sleep(Duration::from_millis(200));
    assert!(frames.take_timed(|_, _, _| ()).is_none(), "paused");

    // Larger, as in the viewer: the picture showing is drawn again at
    // the new size, and it stays paused.
    controls
        .send(Control::Size {
            width: 160,
            height: 160,
        })
        .unwrap();
    let redrawn = loop {
        if let Some(redrawn) = frames.take_timed(|width, height, _| (width, height)) {
            break redrawn;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(redrawn, ((160, 90), last));
    std::thread::sleep(Duration::from_millis(200));
    assert!(frames.take_timed(|_, _, _| ()).is_none(), "still paused");
    // Moving past the last picture shows the last one.
    controls.send(Control::Seek(60_000)).unwrap();
    assert!(shown() >= 1900);
    stop.store(true, Ordering::Relaxed);
    player.join().unwrap().unwrap();
}

/// In a file, sound trails the pictures it plays with, by up to a
/// second. With pictures queued and none shown yet, the decoder still
/// reads on to the sound that plays with them.
#[test]
fn sound_keeps_ahead_while_pictures_wait() {
    // As a phone or a fragmented MP4 has it: a second of pictures, then
    // the second's sound.
    for name in ["video-fragmented.mp4", "video-aac.mp4", "video-opus.webm"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/fixtures")
            .join(name);
        let progress = Arc::new(Progress::new(None));
        progress.downloaded(std::fs::metadata(&path).unwrap().len());
        let interrupt = Arc::new(AtomicBool::new(false));
        let download = Download {
            file: File::open(&path).unwrap(),
            at: 0,
            progress,
            interrupt: interrupt.clone(),
        };
        let shared = Arc::new(Shared::new((80, 80), 1.0, interrupt));
        let decoder = {
            let shared = shared.clone();
            std::thread::spawn(move || {
                decode(
                    download,
                    true,
                    false,
                    #[cfg(target_os = "linux")]
                    None,
                    &shared,
                );
            })
        };
        let started = Instant::now();
        while shared.lock().pictures.len() < QUEUED_PICTURES {
            assert!(started.elapsed() < Duration::from_secs(5), "{name}");
            std::thread::sleep(Duration::from_millis(5));
        }
        // Until it rests.
        std::thread::sleep(Duration::from_millis(200));
        {
            let state = shared.lock();
            let sound_ms = state.sound_frames as u64 * 1000 / u64::from(RATE);
            assert!(sound_ms >= SOUND_AHEAD_MS, "{name}: {sound_ms} ms of sound");
            assert_eq!(state.pictures.len(), QUEUED_PICTURES, "{name}");
        }
        shared.lock().stop = true;
        shared.changed.notify_all();
        decoder.join().unwrap();
    }
}

#[test]
fn ranges_join_and_tell_their_gaps() {
    let mut ranges = Ranges::default();
    ranges.add(10, 20);
    ranges.add(30, 40);
    assert_eq!((ranges.run(5), ranges.run(10), ranges.run(15)), (0, 10, 5));
    assert_eq!(ranges.run(20), 0);
    assert_eq!(ranges.gap(0), (0, Some(10)));
    assert_eq!(ranges.gap(12), (20, Some(30)));
    assert_eq!(ranges.gap(35), (40, None));
    ranges.add(20, 30);
    assert_eq!(ranges, Ranges(vec![(10, 40)]), "touching ranges join");
    ranges.add(0, 5);
    ranges.add(3, 50);
    assert_eq!(ranges, Ranges(vec![(0, 50)]));
    ranges.add(7, 7);
    assert_eq!(ranges, Ranges(vec![(0, 50)]), "nothing added");
}

/// A read waits at a byte, which arrives before the read wakes to take
/// it: the wait is over, so it isn't reported. One past what arrived
/// still is, once.
#[test]
fn a_wait_whose_bytes_arrived_before_the_read_woke_is_not_reported() {
    let progress = Progress::new(Some(100));
    progress.lock().needed = Some(0);
    progress.arrived(0, 50, Some(100));
    assert_eq!(progress.needed(), None, "it's there");
    progress.lock().needed = Some(50);
    assert_eq!(progress.needed(), Some(50));
    assert_eq!(progress.needed(), None, "once for each wait");
}

#[test]
fn reading_waits_for_the_download() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("video");
    // Bytes in the file count once Icebreak says they arrived: until
    // then, they may be a hole the download hasn't filled.
    std::fs::write(&path, b"abcdef").unwrap();
    let progress = Arc::new(Progress::new(None));
    progress.arrived(0, 3, None);
    let mut download = Download {
        file: File::open(&path).unwrap(),
        at: 0,
        progress: progress.clone(),
        interrupt: Arc::new(AtomicBool::new(false)),
    };
    assert_eq!(download.size(), None);
    let reader = std::thread::spawn(move || {
        let mut read = Vec::new();
        download.read_to_end(&mut read).unwrap();
        (read, download.size())
    });
    // It reports the byte it waits for, once.
    let started = Instant::now();
    let needed = loop {
        if let Some(needed) = progress.needed() {
            break needed;
        }
        assert!(started.elapsed() < Duration::from_secs(5), "it waits");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(needed, 3);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(progress.needed(), None, "reported once");
    progress.downloaded(6);
    let (read, size) = reader.join().unwrap();
    assert_eq!(read, b"abcdef");
    assert_eq!(size, Some(6));
}

/// An MP4 whose index comes last, as OBS and many recorders write them,
/// opens from its last bytes, before the rest arrives: its read past
/// the pictures reports the byte it needs.
#[test]
fn opens_from_an_index_at_the_end() {
    let video = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testing/fixtures/gif-av1.mp4"),
    )
    .unwrap();
    // Its boxes: ftyp, free, mdat, moov. A megabyte of `free` before the
    // moov stands for a long video's pictures, leaving their offsets as
    // they are.
    let mut at = 0;
    let mut moov = None;
    while at + 8 <= video.len() {
        let size = u32::from_be_bytes(video[at..at + 4].try_into().unwrap()) as usize;
        if &video[at + 4..at + 8] == b"moov" {
            moov = Some(at);
        }
        at += size;
    }
    let moov = moov.expect("an index at the end");
    let padding = 1 << 20;
    let mut file = video[..moov].to_vec();
    file.extend_from_slice(&(padding as u32 + 8).to_be_bytes());
    file.extend_from_slice(b"free");
    file.resize(file.len() + padding, 0);
    let index = file.len() as u64;
    file.extend_from_slice(&video[moov..]);
    let size = file.len() as u64;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("video.mp4");
    std::fs::write(&path, &file).unwrap();
    let frames = icebreak_model::frames::Frames::create(160, 90).unwrap();
    let writer = Writer::open(&frames.path().unwrap()).unwrap();
    let (controls, received) = channel::channel();
    let (reports, reported) = channel::channel();
    let stop = Arc::new(AtomicBool::new(false));
    // The start, as FFmpeg probes its first 2 KB, then the pictures.
    controls
        .send(Control::Arrived {
            from: 0,
            to: moov as u64 + 4096,
            size: Some(size),
        })
        .unwrap();
    let job = Playing {
        path,
        size: Some(size),
        width: 80,
        height: 80,
        sound: false,
        audio: false,
        speakers: None,
        volume: 1.0,
        gpu: None,
    };
    let player = {
        let stop = stop.clone();
        std::thread::spawn(move || {
            play(job, writer, received, &stop, &mut |report| {
                let _ = reports.send(report);
            })
        })
    };
    let report = || reported.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(report(), Report::Needs { at: index });
    controls
        .send(Control::Arrived {
            from: index,
            to: size,
            size: Some(size),
        })
        .unwrap();
    assert!(matches!(report(), Report::Opened { .. }), "opened");
    controls
        .send(Control::Downloaded { size: Some(size) })
        .unwrap();
    let started = Instant::now();
    while frames.take_timed(|_, _, _| ()).is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "a picture shows"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    stop.store(true, Ordering::Relaxed);
    player.join().unwrap().unwrap();
}

/// A decoder that panics fails the job rather than leaving it waiting, and
/// the job's threads still end.
#[test]
fn a_panicking_thread_fails_the_video_and_all_end() {
    let shared = Arc::new(Shared::new((1, 1), 1.0, Arc::new(AtomicBool::new(false))));
    let mut threads = player::Threads {
        shared: shared.clone(),
        running: Vec::new(),
    };
    // One that only a stop ends, as the decoder waits for room.
    threads
        .start("test-waits", |shared| {
            let mut state = shared.lock();
            while !state.stop {
                state = shared
                    .changed
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        })
        .unwrap();
    threads
        .start("test-panics", |_| panic!("a decoder gave up"))
        .unwrap();
    let started = Instant::now();
    while shared.lock().failed.is_none() {
        assert!(started.elapsed() < Duration::from_secs(5), "it says so");
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(threads);
    assert_eq!(Arc::strong_count(&shared), 1, "both ended");
}
