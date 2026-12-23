//! The worker on each transport: a process of its own, as desktop runs it,
//! and a thread, as a phone does. The process is this test binary, run as
//! the worker.

use std::{net::TcpListener, path::Path};

use super::*;
use crate::stream_worker::worker::{Pictures, STOP_WAIT, Transport};

/// The worker of a test's process transport; nothing in a test run.
#[test]
fn as_worker() {
    if std::env::var_os("ICEBREAK_TEST_WORKER").is_some() {
        icebreak_audio::audio_io::silence_audio();
        crate::stream_worker::run().unwrap();
    }
}

/// This test binary as a worker program, through a script that names it
/// [`as_worker`].
#[cfg(unix)]
fn program() -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    static SCRIPT: std::sync::OnceLock<tempfile::TempPath> = std::sync::OnceLock::new();
    SCRIPT
        .get_or_init(|| {
            let test = std::env::current_exe().unwrap();
            let mut script = tempfile::NamedTempFile::new().unwrap();
            writeln!(
                script,
                "#!/bin/sh\nICEBREAK_TEST_WORKER=1 exec '{}' --exact \
                 stream_worker::tests::transport::as_worker --nocapture -q",
                test.display()
            )
            .unwrap();
            script
                .as_file()
                .set_permissions(std::fs::Permissions::from_mode(0o755))
                .unwrap();
            script.into_temp_path()
        })
        .to_path_buf()
}

/// Each transport with its name, made anew for every worker.
pub(super) type Transports = Vec<(&'static str, fn() -> Transport)>;

/// Both transports, by name. Where there's no shell to name the test binary
/// with, only the thread.
pub(super) fn transports() -> Transports {
    let mut transports: Transports = vec![("thread", || Transport::Thread)];
    #[cfg(unix)]
    transports.push(("process", || Transport::Process(program())));
    transports
}

/// What `start` gives, trying again while the worker's script is busy: a
/// process another test forks holds it open for writing until it execs.
pub(super) fn started<T>(mut start: impl FnMut() -> Result<T>) -> T {
    const TEXT_FILE_BUSY: i32 = 26;
    for _ in 0..200 {
        match start() {
            Ok(started) => return started,
            Err(error)
                if error
                    .root_cause()
                    .downcast_ref::<std::io::Error>()
                    .and_then(std::io::Error::raw_os_error)
                    == Some(TEXT_FILE_BUSY) =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("{error:#}"),
        }
    }
    panic!("the worker's script stayed busy for a second");
}

/// The next report, within ten seconds; none once the worker is gone.
pub(super) fn next(reports: &mut mpsc::UnboundedReceiver<Report>) -> Option<Report> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match reports.try_recv() {
            Ok(report) => return Some(report),
            Err(mpsc::error::TryRecvError::Disconnected) => return None,
            Err(mpsc::error::TryRecvError::Empty) => {
                assert!(Instant::now() < deadline, "no report came");
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../testing/fixtures")
        .join(name)
}

/// Plays the fixture `name`, all there, with pictures up to `frame`.
fn play(
    transport: fn() -> Transport,
    name: &str,
    frame: Option<(u32, u32)>,
) -> (Worker, Frames, mpsc::UnboundedReceiver<Report>) {
    let path = fixture(name);
    let size = std::fs::metadata(&path).unwrap().len();
    let (mut worker, frames, reports) =
        started(|| Worker::play_on(transport(), path.clone(), Some(size), frame, None, 1.0));
    worker
        .tell(&Control::Downloaded { size: Some(size) })
        .unwrap();
    (worker, frames, reports)
}

/// A sound file's times and end come the same way on both, and it moves.
#[test]
fn a_sound_file_plays_and_moves_on_each_transport() {
    icebreak_audio::audio_io::silence_audio();
    for (name, transport) in transports() {
        let (mut worker, frames, mut reports) = play(transport, "voice-tone.ogg", None);
        assert_eq!(next(&mut reports), Some(Report::Ready), "{name}");
        frames.unlink();
        let opened = next(&mut reports);
        assert!(
            matches!(opened, Some(Report::Opened { sound: true, .. })),
            "{name}: {opened:?}"
        );
        let mut times = vec![];
        loop {
            match next(&mut reports) {
                Some(Report::Played { time_ms }) => times.push(time_ms),
                Some(Report::Finished) => break,
                other => panic!("{name}: {other:?}"),
            }
        }
        assert!(
            times.windows(2).all(|pair| pair[0] <= pair[1]),
            "{name}: {times:?}"
        );
        assert!(*times.last().unwrap() >= 1500, "{name}: {times:?}");
        worker.tell(&Control::Seek(1000)).unwrap();
        worker.tell(&Control::Play).unwrap();
        let moved = loop {
            if let Some(Report::Played { time_ms }) = next(&mut reports) {
                break time_ms;
            }
        };
        assert!((1000..1500).contains(&moved), "{name}: {moved}");
        drop(worker);
        while next(&mut reports).is_some() {}
    }
}

/// A video's pictures reach the window's frames on both.
#[test]
fn a_video_draws_its_pictures_on_each_transport() {
    icebreak_audio::audio_io::silence_audio();
    for (name, transport) in transports() {
        let (worker, frames, mut reports) = play(transport, "video-aac.mp4", Some((80, 80)));
        assert_eq!(next(&mut reports), Some(Report::Ready), "{name}");
        frames.unlink();
        let mut times = vec![];
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut finished = false;
        while !finished {
            assert!(Instant::now() < deadline, "{name}: it plays to the end");
            while let Ok(report) = reports.try_recv() {
                match report {
                    Report::Opened { width, height, .. } => {
                        assert_eq!((width, height), (160, 90), "{name}");
                    }
                    Report::Finished => finished = true,
                    Report::Ended { error } => panic!("{name}: {error:?}"),
                    _ => {}
                }
            }
            if let Some((size, time)) = frames.take_timed(|width, height, _| (width, height)) {
                assert_eq!(size, (80, 45), "{name}: fit to the size asked for");
                times.push(time);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        times.extend(frames.take_timed(|_, _, _| ()).map(|(_, time)| time));
        assert!(
            times.windows(2).all(|pair| pair[0] < pair[1]),
            "{name}: {times:?}"
        );
        assert!(times.len() > 20, "{name}: {times:?}");
        drop(worker);
    }
}

/// A job that does nothing ends by itself on both.
#[test]
fn an_empty_job_ends_by_itself_on_each_transport() {
    for (name, transport) in transports() {
        let job = Job::Glance {
            screens: vec![],
            windows: vec![],
            width: 320,
            height: 180,
        };
        let (_worker, mut reports) =
            started(|| Worker::launch(transport(), job.clone(), None, None));
        assert_eq!(next(&mut reports), Some(Report::Ready), "{name}");
        assert_eq!(
            next(&mut reports),
            Some(Report::Ended { error: None }),
            "{name}"
        );
        assert_eq!(next(&mut reports), None, "{name}");
    }
}

/// A thread worker that panics is a worker that failed: the UI hears it, the
/// log says why, and the app goes on.
#[cfg(unix)]
#[test]
fn a_panic_on_the_thread_is_the_worker_failing() {
    let logged = Arc::new(Mutex::new(Vec::new()));
    let writer = logged.clone();
    let logger = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || super::lifecycle::Logged(writer.clone()))
        .finish();
    let _logging = tracing::subscriber::set_default(logger);
    let job = Job::Play {
        file: PathBuf::new(),
        size: None,
        frames: PathBuf::new(),
        width: 80,
        height: 45,
        speakers: None,
        volume: 1.0,
        audio: false,
        gpu: None,
    };
    let (mut worker, mut reports) = Worker::running(&job, |controls, _, report| {
        report(Report::Ready);
        let _ = controls.recv();
        panic!("a decoder gave up");
    })
    .unwrap();
    assert_eq!(next(&mut reports), Some(Report::Ready));
    worker.tell(&Control::Play).unwrap();
    assert_eq!(
        next(&mut reports),
        Some(Report::Ended {
            error: Some("The video stopped unexpectedly.".into())
        })
    );
    assert_eq!(next(&mut reports), None);
    assert!(worker.tell(&Control::Play).is_err(), "it's gone");
    drop(worker);
    let log = String::from_utf8(logged.lock().unwrap().clone()).unwrap();
    assert!(log.contains("panicked: a decoder gave up"), "{log}");
}

/// Stopping a thread that doesn't heed it waits only so long.
#[test]
fn a_stop_waits_only_so_long() {
    let job = Job::Glance {
        screens: vec![],
        windows: vec![],
        width: 1,
        height: 1,
    };
    let (worker, _reports) = Worker::running(&job, |_, _, _| {
        std::thread::sleep(STOP_WAIT + Duration::from_secs(1));
    })
    .unwrap();
    let stopping = Instant::now();
    drop(worker);
    assert!(stopping.elapsed() >= STOP_WAIT);
    assert!(stopping.elapsed() < STOP_WAIT + Duration::from_millis(500));
}

/// Starting and stopping thread workers leaves no thread, file descriptor
/// or growing memory behind. It counts the process's, so it runs in one of
/// its own.
#[cfg(target_os = "linux")]
#[test]
fn starting_and_stopping_leaks_nothing() {
    if std::env::var_os("ICEBREAK_TEST_LEAKS").is_some() {
        return count_leaks();
    }
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "stream_worker::tests::transport::starting_and_stopping_leaks_nothing",
            "--nocapture",
        ])
        .env("ICEBREAK_TEST_LEAKS", "1")
        .status()
        .unwrap();
    assert!(status.success());
}

#[cfg(target_os = "linux")]
fn count_leaks() {
    icebreak_audio::audio_io::silence_audio();
    // Takes the connection, as TCP does, and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = StreamServer {
        stream_key: "guild:1:2:3".into(),
        user_id: "4".into(),
        session_id: "session".into(),
        rtc_server_id: "5".into(),
        token: "token".into(),
        endpoint: format!("ws://{}", silent.local_addr().unwrap()),
    };
    let round = || {
        // A video stopped as it plays.
        let (worker, frames, mut reports) =
            play(|| Transport::Thread, "video-aac.mp4", Some((80, 80)));
        while !matches!(next(&mut reports), Some(Report::Opened { .. })) {}
        drop((worker, frames));
        // A sound file stopped as it plays.
        let (worker, frames, mut reports) = play(|| Transport::Thread, "voice-tone.ogg", None);
        while !matches!(next(&mut reports), Some(Report::Played { .. })) {}
        drop((worker, frames));
        // A video stopped while it waits for its download.
        let (worker, frames, mut reports) = Worker::play_on(
            Transport::Thread,
            fixture("video-aac.mp4"),
            None,
            Some((80, 80)),
            None,
            1.0,
        )
        .unwrap();
        while !matches!(next(&mut reports), Some(Report::Needs { .. })) {}
        drop((worker, frames));
        // A stream stopped while its server hasn't answered.
        let transport = Transport::Thread;
        let Pictures {
            frames,
            path,
            writer,
        } = transport.pictures(WATCH_WIDTH, WATCH_HEIGHT).unwrap();
        let job = Job::Watch {
            server: server.clone(),
            frames: path,
            width: WATCH_WIDTH,
            height: WATCH_HEIGHT,
            speakers: None,
            deafened: false,
            volume: 1.0,
            gpu: None,
            sound_only: false,
        };
        let (worker, mut reports) = Worker::launch(transport, job, writer, None).unwrap();
        assert_eq!(next(&mut reports), Some(Report::Ready));
        std::thread::sleep(Duration::from_millis(20));
        let stopping = Instant::now();
        drop((worker, frames));
        assert!(stopping.elapsed() < STOP_WAIT, "{:?}", stopping.elapsed());
    };
    let count = |directory: &str| std::fs::read_dir(directory).unwrap().count();
    let resident = || {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .unwrap();
        line.split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    // Threads and descriptors once those ending have ended.
    let settled = |threads: usize, files: usize| {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let now = (count("/proc/self/task"), count("/proc/self/fd"));
            if (now.0 <= threads && now.1 <= files) || Instant::now() >= deadline {
                return now;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let (mut threads, mut files) = (usize::MAX, usize::MAX);
    // What the first rounds make once: allocator arenas, lazy statics.
    for _ in 0..5 {
        round();
    }
    std::thread::sleep(Duration::from_secs(1));
    let now = settled(threads, files);
    (threads, files) = (count("/proc/self/task").min(now.0), now.1);
    let before = resident();
    for _ in 0..50 {
        round();
    }
    let after = settled(threads, files);
    let memory = resident();
    println!(
        "threads {threads} -> {}, descriptors {files} -> {}, resident {before} -> {memory} KiB",
        after.0, after.1
    );
    assert!(after.0 <= threads, "threads {threads} -> {}", after.0);
    assert!(after.1 <= files, "descriptors {files} -> {}", after.1);
    // A round's frames alone are tens of megabytes were they kept.
    assert!(memory < before + 64 * 1024, "{before} -> {memory} KiB");
}
