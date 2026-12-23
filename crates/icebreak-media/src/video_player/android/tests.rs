//! The whole player on a phone, or an emulator: the file is read, decoded
//! into AHardwareBuffers and played to the end. An emulator has only
//! software decoders, so these allow them.

use std::{sync::mpsc as channel, time::Instant};

use icebreak_media_hw::{
    android::SOFTWARE,
    display::{self, Display},
};
use icebreak_model::frames::Frames;

use super::super::*;

/// A player running on its own thread, as the stream worker runs one.
struct Playing {
    frames: Frames,
    controls: channel::Sender<Control>,
    reports: channel::Receiver<Report>,
    stop: Arc<AtomicBool>,
    player: std::thread::JoinHandle<Result<()>>,
    _directory: tempfile::TempDir,
    /// The pictures taken, and the last time reported.
    pictures: usize,
    played_ms: u64,
    opened: Option<(u32, u32, Option<u64>)>,
    finished: bool,
}

impl Playing {
    fn start(name: &str, file: &[u8]) -> Self {
        // SAFETY: the tests run one at a time (--test-threads=1), and no
        // other thread reads the environment as this sets it.
        unsafe { std::env::set_var(SOFTWARE, "1") };
        display::set(Display {
            gpu: true,
            ..Display::default()
        });
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(name);
        std::fs::write(&path, file).unwrap();
        let (frames, writer) = Frames::shared(640, 360, None).unwrap();
        let (controls, received) = channel::channel();
        let size = file.len() as u64;
        controls
            .send(Control::Downloaded { size: Some(size) })
            .unwrap();
        let (reports, reported) = channel::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let job = crate::video_player::Playing {
            path,
            size: Some(size),
            width: 640,
            height: 360,
            // A test binary has no Android context for speakers.
            sound: false,
            audio: false,
            speakers: None,
            volume: 0.2,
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
        Self {
            frames,
            controls,
            reports: reported,
            stop,
            player,
            _directory: directory,
            pictures: 0,
            played_ms: 0,
            opened: None,
            finished: false,
        }
    }

    /// Takes pictures and reports for `time`, or until `done`.
    fn watch(&mut self, time: Duration, done: impl Fn(&Self) -> bool) {
        let until = Instant::now() + time;
        while Instant::now() < until && !done(self) {
            if self.frames.take_gpu().is_some() {
                self.pictures += 1;
            }
            while let Ok(report) = self.reports.try_recv() {
                match report {
                    Report::Opened {
                        duration_ms,
                        width,
                        height,
                        ..
                    } => self.opened = Some((width, height, duration_ms)),
                    Report::Played { time_ms } => self.played_ms = time_ms,
                    Report::Finished => self.finished = true,
                    _ => {}
                }
            }
            assert!(!self.player.is_finished(), "the player ended early");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn end(self) {
        self.stop.store(true, Ordering::Relaxed);
        self.player.join().unwrap().unwrap();
    }
}

#[test]
fn plays_each_kind_of_video_file_to_the_end() {
    for (name, file, size) in [
        (
            "h264.mp4",
            &include_bytes!("../../../../../testing/fixtures/video-aac.mp4")[..],
            (160, 90),
        ),
        (
            "h265.mp4",
            &include_bytes!("../../../../../testing/fixtures/video-hevc-opus.mp4")[..],
            (160, 90),
        ),
        (
            "vp9.webm",
            &include_bytes!("../../../../../testing/fixtures/video-opus.webm")[..],
            (160, 90),
        ),
        (
            "turned.mp4",
            &include_bytes!("../../../../../testing/fixtures/video-rotate-90.mp4")[..],
            (90, 160),
        ),
    ] {
        let started = Instant::now();
        let mut playing = Playing::start(name, file);
        playing.watch(Duration::from_secs(15), |playing| playing.finished);
        let (width, height, length) = playing.opened.unwrap_or_else(|| panic!("{name}"));
        println!(
            "{name}: {} pictures, played {} ms in {:?}",
            playing.pictures,
            playing.played_ms,
            started.elapsed()
        );
        assert_eq!((width, height), size, "{name}");
        assert!(length.unwrap().abs_diff(2_000) <= 100, "{name}");
        assert!(playing.finished, "{name} didn't finish");
        // Two seconds at 25 pictures a second; a busy emulator drops some.
        assert!(playing.pictures >= 30, "{name}: {}", playing.pictures);
        assert!(playing.played_ms >= 1_800, "{name}");
        playing.end();
    }
}

#[test]
fn pauses_moves_and_rests_while_hidden() {
    let clip = include_bytes!("../../../../../testing/fixtures/video-clip.mp4");
    let mut playing = Playing::start("clip.mp4", clip);
    playing.watch(Duration::from_secs(10), |playing| playing.pictures >= 10);
    assert!(playing.pictures >= 10);

    // Paused, no more pictures come.
    playing.controls.send(Control::Pause).unwrap();
    playing.watch(Duration::from_millis(500), |_| false);
    let held = playing.pictures;
    playing.watch(Duration::from_millis(700), |_| false);
    assert_eq!(playing.pictures, held, "pictures while paused");

    // A move shows the picture there, still paused.
    playing.controls.send(Control::Seek(4_000)).unwrap();
    playing.watch(Duration::from_secs(5), |playing| {
        playing.pictures > held && playing.played_ms == 4_000
    });
    assert_eq!(playing.pictures, held + 1);
    assert_eq!(playing.played_ms, 4_000);

    // Hidden, it waits where it is.
    playing.controls.send(Control::Play).unwrap();
    playing.watch(Duration::from_millis(500), |_| false);
    playing.frames.set_hidden(true);
    playing.watch(Duration::from_millis(500), |_| false);
    let (held, at) = (playing.pictures, playing.played_ms);
    playing.watch(Duration::from_millis(1_000), |_| false);
    assert_eq!(playing.pictures, held, "pictures while hidden");
    assert_eq!(playing.played_ms, at, "time while hidden");

    // Shown again, it goes on from there to the end.
    playing.frames.set_hidden(false);
    playing.watch(Duration::from_secs(10), |playing| playing.finished);
    assert!(playing.finished);
    assert!(playing.pictures > held + 15, "{}", playing.pictures - held);

    // Played again, it starts over.
    let held = playing.pictures;
    playing.controls.send(Control::Play).unwrap();
    playing.watch(Duration::from_secs(5), |playing| {
        playing.pictures > held + 10
    });
    assert!(playing.pictures > held + 10, "no replay");
    assert!(playing.played_ms < 4_000);
    playing.end();
}

/// The decoder's thread alone, its queues taken as the player takes them:
/// the sound of each kind of file decodes to its length.
#[test]
fn decodes_a_files_sound() {
    // SAFETY: as in `Playing::start`.
    unsafe { std::env::set_var(SOFTWARE, "1") };
    display::set(Display {
        gpu: true,
        ..Display::default()
    });
    for (name, file) in [
        (
            "aac.mp4",
            &include_bytes!("../../../../../testing/fixtures/video-aac.mp4")[..],
        ),
        (
            "opus.mp4",
            &include_bytes!("../../../../../testing/fixtures/video-hevc-opus.mp4")[..],
        ),
        (
            "opus.webm",
            &include_bytes!("../../../../../testing/fixtures/video-opus.webm")[..],
        ),
    ] {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(name);
        std::fs::write(&path, file).unwrap();
        let progress = Arc::new(Progress::new(Some(file.len() as u64)));
        progress.downloaded(file.len() as u64);
        let interrupt = Arc::new(AtomicBool::new(false));
        let download = Download {
            file: File::open(&path).unwrap(),
            at: 0,
            progress,
            interrupt: interrupt.clone(),
        };
        let shared = Arc::new(Shared::new((640, 360), 1.0, interrupt));
        let decoder = {
            let shared = shared.clone();
            std::thread::spawn(move || super::decode(download, true, &shared))
        };
        let until = Instant::now() + Duration::from_secs(15);
        let (mut frames, mut pictures, mut loudest) = (0, 0, 0.0f32);
        loop {
            let mut state = shared.lock();
            assert_eq!(state.failed, None, "{name}");
            pictures += state.pictures.drain(..).count();
            for sound in state.sound.drain(..) {
                frames += sound.samples.len() / CHANNELS;
                loudest = sound
                    .samples
                    .iter()
                    .fold(loudest, |most, sample| most.max(sample.abs()));
            }
            state.sound_frames = 0;
            let ended = state.ended;
            drop(state);
            shared.changed.notify_all();
            if ended {
                break;
            }
            assert!(Instant::now() < until, "{name} didn't end");
            std::thread::sleep(Duration::from_millis(5));
        }
        let heard = frames as f64 / f64::from(RATE);
        println!("{name}: {heard} s of sound peaking at {loudest}, {pictures} pictures");
        assert!(
            shared.lock().opened.as_ref().is_some_and(|file| file.sound),
            "{name}"
        );
        assert!((heard - 2.0).abs() < 0.15, "{name} gives {heard} s");
        assert!(loudest > 0.05, "{name} is silent");
        assert!(pictures >= 45, "{name}: {pictures}");
        shared.lock().stop = true;
        shared.changed.notify_all();
        decoder.join().unwrap();
    }
}
