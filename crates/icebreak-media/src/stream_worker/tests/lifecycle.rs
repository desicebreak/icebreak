use super::*;

#[test]
fn stream_start_retries_until_the_decoder_outputs_a_picture() {
    let start = Instant::now();
    let mut waiting = Some(start);
    // The decoder can consume a whole run of frames without a picture
    // or an error. Receiving frames must not postpone the next request.
    let requests: Vec<_> = (0..=1200)
        .step_by(10)
        .filter(|&ms| retry_first_picture(&mut waiting, start + Duration::from_millis(ms)))
        .collect();
    assert_eq!(requests, [500, 1000]);
    waiting = None;
    assert!(!retry_first_picture(
        &mut waiting,
        start + Duration::from_secs(2)
    ));
}

/// A share runs at the rate asked, not at the 60 Icebreak's menu stops at;
/// one beyond any screen's doesn't spin.
#[test]
fn a_share_keeps_the_frame_rate_asked() {
    for fps in [1, 5, 15, 30, 60, 90, 144, 240, 500] {
        assert_eq!(share_fps(fps), fps);
    }
    assert_eq!(share_fps(0), 1);
    assert_eq!(share_fps(u32::MAX), FASTEST);
}

/// A worker that dies without a [`Report::Ended`] logs a warning with
/// how it ended and the job it had, and the UI still gets the popup's
/// error.
#[cfg(unix)]
#[test]
fn a_worker_that_dies_says_how() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().unwrap();
    let died = |script: &str| {
        let worker = directory.path().join("worker");
        std::fs::write(&worker, format!("#!/bin/sh\nread job\n{script}\n")).unwrap();
        std::fs::set_permissions(&worker, std::fs::Permissions::from_mode(0o755)).unwrap();
        let logged = Arc::new(Mutex::new(Vec::new()));
        let writer = logged.clone();
        let logger = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || Logged(writer.clone()))
            .finish();
        let _logging = tracing::subscriber::set_default(logger);
        // SAFETY: only this test starts a worker and reads the variable,
        // and no test running beside it changes the environment.
        unsafe { std::env::set_var("ICEBREAK_STREAM_WORKER", &worker) };
        let (worker, mut reports) = start_written(&Job::Glance {
            screens: vec![],
            windows: vec![],
            width: 320,
            height: 180,
        });
        assert_eq!(
            reports.blocking_recv(),
            Some(Report::Ended {
                error: Some("Screen sharing stopped unexpectedly.".into())
            })
        );
        drop(worker);
        String::from_utf8(logged.lock().unwrap().clone()).unwrap()
    };

    // No core file: the shell's would be in the way.
    let log = died("ulimit -c 0; kill -SEGV $$");
    assert!(log.contains("WARN"), "{log}");
    assert!(
        log.contains("the stream worker ended without saying why"),
        "{log}"
    );
    assert!(log.contains("exit=\"signal=11 (SIGSEGV"), "{log}");
    assert!(log.contains("job=\"glance\""), "{log}");
    assert!(log.contains("size=\"up to 320x180\""), "{log}");
    assert!(log.contains("engine=\"unknown\""), "{log}");

    let log = died("exit 3");
    assert!(log.contains("exit=\"code=3\""), "{log}");
}

/// Starts a worker from a script the test has just written. A process
/// that another test forks at that moment holds the script open for
/// writing until it execs, and running the script then fails with "Text
/// file busy" (ETXTBSY), so this tries again until the fork lets go.
#[cfg(unix)]
fn start_written(job: &Job) -> (Worker, mpsc::UnboundedReceiver<Report>) {
    const TEXT_FILE_BUSY: i32 = 26;
    for _ in 0..200 {
        match Worker::start(job.clone()) {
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

/// Collects a test's log.
#[cfg(unix)]
pub(super) struct Logged(pub(super) Arc<Mutex<Vec<u8>>>);

#[cfg(unix)]
impl Write for Logged {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(unix)]
#[test]
fn says_which_signal_ended_it() {
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;
    assert_eq!(how(ExitStatus::from_raw(11)), "signal=11 (SIGSEGV)");
    assert_eq!(
        how(ExitStatus::from_raw(6 | 0x80)),
        "signal=6 (SIGABRT, core dumped)"
    );
    assert_eq!(how(ExitStatus::from_raw(1 << 8)), "code=1");
}

#[test]
fn the_worker_is_the_running_icebreak() {
    // Here that's the test binary, which lists its tests and exits.
    let program = running_icebreak().unwrap();
    let status = std::process::Command::new(program)
        .args(["--list", "--format", "terse"])
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn fits_frames_with_even_sizes() {
    assert_eq!(fit(1920, 1080, (1280, 720)), (1280, 720));
    assert_eq!(fit(3440, 1440, (1280, 720)), (1280, 534));
    assert_eq!(fit(801, 601, (1280, 720)), (800, 600), "never larger");
}

/// An ultrawide or upright screen keeps its own size at its number of lines.
#[test]
fn a_share_keeps_to_its_resolutions_lines() {
    let sent = |width, height, at: Resolution| Resolution::fit(width, height, at.bounds());
    assert_eq!(sent(3440, 1440, Resolution::P1440), (3440, 1440));
    assert_eq!(sent(1440, 2560, Resolution::P1440), (1440, 2560));
    assert_eq!(sent(1080, 1920, Resolution::P720), (720, 1280));
    assert_eq!(sent(1920, 1080, Resolution::P720), (1280, 720));
    assert_eq!(sent(5120, 1440, Resolution::P1440), (3840, 1080), "4K wide");
    assert!(!Resolution::P1440.suits(Some((1080, 1920))));
    assert!(Resolution::P1080.suits(Some((1080, 1920))));
    assert!(Resolution::Source.suits(Some((640, 360))));
}

#[test]
fn switches_to_the_last_source_asked_for() {
    let frames = Frames::create(PREVIEW.0, PREVIEW.1).unwrap();
    let (controls, received) = channel::channel();
    let mut sink = Sink {
        writer: Writer::open(&frames.path().unwrap()).unwrap(),
        controls: received,
        server: None,
        sound: StreamAudio::Off,
        audio_error: None,
        video: None,
        bounds: Resolution::Source.bounds(),
        fps: 30,
        ceiling: Default::default(),
        #[cfg(not(target_os = "linux"))]
        effort: Effort::Light,
        #[cfg(not(target_os = "linux"))]
        hardware: false,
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
    let mut report = |_| {};
    assert_eq!(sink.check(&mut report).unwrap(), None);
    controls.send(Control::Switch(Source::Display(1))).unwrap();
    controls.send(Control::Switch(Source::Window(2))).unwrap();
    assert_eq!(sink.check(&mut report).unwrap(), Some(Source::Window(2)));
    assert_eq!(sink.check(&mut report).unwrap(), None);
}

/// With the GPU, AV1 and H265 before H264 where they open, and an
/// encoder for the first; without it, H264 alone, on x264.
#[cfg(not(target_os = "linux"))]
#[test]
fn offers_the_gpus_codecs_first() {
    use super::super::cpu_share::InMemory;
    let frames = Frames::create(PREVIEW.0, PREVIEW.1).unwrap();
    let (_controls, received) = channel::channel();
    let mut sink = Sink {
        writer: Writer::open(&frames.path().unwrap()).unwrap(),
        controls: received,
        server: None,
        sound: StreamAudio::Off,
        audio_error: None,
        video: None,
        bounds: Resolution::Source.bounds(),
        fps: 30,
        ceiling: Default::default(),
        effort: Effort::Light,
        hardware: true,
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
    let black = I420Buffer::new(320, 180);
    let (offers, encoder) = sink.offers(&InMemory(&black)).unwrap();
    eprintln!("offering {offers:?}, encoding with {}", encoder.engine());
    assert_eq!(offers.last(), Some(&Codec::H264));
    let mut order = [Codec::Av1, Codec::H265, Codec::H264].iter();
    assert!(
        offers.iter().all(|codec| order.any(|next| next == codec)),
        "in order"
    );
    assert_eq!(encoder.codec(), offers[0]);
    sink.hardware = false;
    let (offers, encoder) = sink.offers(&InMemory(&black)).unwrap();
    assert_eq!((offers, encoder.engine()), (vec![Codec::H264], "x264"));
}
