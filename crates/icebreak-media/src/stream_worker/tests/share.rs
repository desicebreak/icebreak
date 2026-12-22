use super::*;

/// The test pattern, on a GPU on Linux and on the CPU elsewhere, is sent
/// smaller or larger as the stream's quality says. On the CPU the window
/// previews it at that size too; on a GPU it previews once there's a
/// stream to encode for, which this has none of.
#[test]
fn live_stream_quality_changes_the_size_of_a_running_test_pattern() {
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let job = Job::Share {
        audio: StreamAudio::All,
        source: Source::TestPattern,
        hide_cursor: false,
        frames: frames.path().unwrap(),
        width: 320,
        height: 180,
        fps: 60,
        ceiling: Default::default(),
        effort: Effort::Light,
        hardware: false,
        gpu_effort: Effort::Light,
        enhanced_preview: false,
        gpu: None,
        engines: None,
    };
    let (input, mut feed) = std::io::pipe().unwrap();
    writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
    let (sender, reports) = std::sync::mpsc::channel();
    let serving = std::thread::spawn(move || {
        serve(Box::new(BufReader::new(input)), &mut |report| {
            sender.send(report).unwrap();
        });
    });
    assert_eq!(reports.recv().unwrap(), Report::Ready);
    // On Linux a GPU share says what it found to encode with, or ends
    // where nothing does.
    let mut first = reports.recv().unwrap();
    let on_gpu = cfg!(target_os = "linux");
    if on_gpu {
        if let Report::Ended { error } = &first {
            eprintln!("no GPU encodes a share here: {error:?}");
            writeln!(feed, "stop").unwrap();
            serving.join().unwrap();
            return;
        }
        assert!(matches!(first, Report::Engines(_)), "{first:?}");
        first = reports.recv().unwrap();
    }
    assert_eq!(
        first,
        Report::Sharing {
            width: 320,
            height: 180
        }
    );
    assert_eq!(
        reports.recv().unwrap(),
        Report::SourceSize {
            width: 640,
            height: 360
        }
    );
    let quality = Control::Quality {
        resolution: Resolution::Source,
        fps: 5,
    };
    writeln!(feed, "{}", serde_json::to_string(&quality).unwrap()).unwrap();
    assert_eq!(
        reports.recv_timeout(Duration::from_secs(5)).unwrap(),
        Report::Sharing {
            width: 640,
            height: 360
        }
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    // On the CPU only; see above.
    let previewed = || {
        frames
            .take(|width, height, pixels| (width, height, pixels.len()))
            .filter(|size| size.0 == 640)
    };
    while !on_gpu && previewed().is_none_or(|size| size != (640, 360, 640 * 360 * 4)) {
        assert!(Instant::now() < deadline, "no resized frame arrived");
        std::thread::sleep(Duration::from_millis(5));
    }
    writeln!(feed, "stop").unwrap();
    serving.join().unwrap();
    let ended = reports
        .iter()
        .find(|report| matches!(report, Report::Ended { .. }));
    assert_eq!(ended, Some(Report::Ended { error: None }));
}

/// The test pattern camera, captured on the CPU: off Linux, where a share
/// can be. Linux shares it on a GPU (`gpu_share`'s tests).
#[cfg(not(target_os = "linux"))]
#[test]
fn shares_a_camera_until_stopped() {
    // SAFETY: tests that read this variable all set it the same way.
    unsafe { std::env::set_var("ICEBREAK_CAMERA_TEST_PATTERN", "1") };
    let listed = shareable();
    let camera = listed
        .iter()
        .find(|listed| listed.title == "Test pattern")
        .expect("the test pattern camera is listed");
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let job = Job::Share {
        audio: StreamAudio::All,
        source: camera.source.clone(),
        hide_cursor: true,
        frames: frames.path().unwrap(),
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
        fps: 30,
        ceiling: Default::default(),
        effort: Effort::Light,
        hardware: false,
        gpu_effort: Effort::Light,
        enhanced_preview: false,
        gpu: None,
        engines: None,
    };
    let (input, mut feed) = std::io::pipe().unwrap();
    writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
    let (sender, reports) = std::sync::mpsc::channel();
    let serving = std::thread::spawn(move || {
        serve(Box::new(BufReader::new(input)), &mut |report| {
            sender.send(report).unwrap();
        });
    });
    assert_eq!(reports.recv().unwrap(), Report::Ready);
    assert_eq!(
        reports.recv_timeout(Duration::from_secs(5)).unwrap(),
        Report::Sharing {
            width: 640,
            height: 360
        }
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let size = loop {
        if let Some(size) = frames.take(|width, height, pixels| (width, height, pixels.len())) {
            break size;
        }
        assert!(Instant::now() < deadline, "no frame arrived");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(size, (640, 360, 640 * 360 * 4));
    writeln!(feed, "stop").unwrap();
    serving.join().unwrap();
    assert_eq!(
        reports.recv().unwrap(),
        Report::SourceTitle("Camera".into())
    );
    assert_eq!(
        reports.recv().unwrap(),
        Report::SourceSize {
            width: 640,
            height: 360
        }
    );
    assert_eq!(reports.recv().unwrap(), Report::Ended { error: None });
}

/// The portal picks where libwebrtc captures through it: in a Wayland
/// session, and not on X11, as on XFCE, nor where no Wayland display is
/// named, where libwebrtc captures through X11.
#[test]
fn the_portal_picks_only_in_a_wayland_session() {
    assert!(wayland_session(Some("wayland"), true));
    assert!(!wayland_session(Some("x11"), false));
    assert!(!wayland_session(Some("x11"), true));
    assert!(!wayland_session(Some("tty"), false));
    assert!(!wayland_session(None, true));
    assert!(!wayland_session(Some("wayland"), false));
}

#[test]
fn a_screen_picture_survives_its_report_line() {
    let report = Report::Screen {
        id: 7,
        source_width: 1920,
        source_height: 1080,
        window: false,
        width: 2,
        height: 1,
        rgba: vec![255, 0, 0, 255, 0, 0, 255, 255],
    };
    let line = serde_json::to_string(&report).unwrap();
    assert!(line.contains(r#""rgba":"/wAA/wAA//8=""#), "{line}");
    assert_eq!(serde_json::from_str::<Report>(&line).unwrap(), report);
    let window = Report::Screen {
        id: 7,
        window: true,
        source_width: 640,
        source_height: 480,
        width: 2,
        height: 1,
        rgba: vec![255; 8],
    };
    assert_eq!(
        serde_json::from_str::<Report>(&serde_json::to_string(&window).unwrap()).unwrap(),
        window
    );
}

#[test]
#[ignore = "needs a desktop with capturable application windows"]
fn glances_at_the_listed_windows() {
    let windows: Vec<u64> = shareable()
        .into_iter()
        .filter_map(|listed| match listed.source {
            Source::Window(id) => Some(id),
            _ => None,
        })
        .take(8)
        .collect();
    assert!(!windows.is_empty(), "no application window is available");
    let job = Job::Glance {
        screens: vec![],
        windows: windows.clone(),
        width: 240,
        height: 135,
    };
    let (input, mut feed) = std::io::pipe().unwrap();
    writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
    let mut pictured = vec![];
    serve(
        Box::new(BufReader::new(input)),
        &mut |report| match report {
            Report::Screen {
                id,
                window,
                width,
                height,
                rgba,
                ..
            } => {
                assert!(window, "window previews must not be routed to displays");
                assert!(windows.contains(&id));
                assert!(width > 0 && width <= 240 && height > 0 && height <= 135);
                assert_eq!(rgba.len(), (width * height * 4) as usize);
                pictured.push(id);
            }
            Report::Ended { error } => assert!(error.is_none(), "{error:?}"),
            _ => {}
        },
    );
    eprintln!(
        "Captured {} of {} window thumbnails",
        pictured.len(),
        windows.len()
    );
    assert!(!pictured.is_empty(), "no application provided a preview");
}

/// Takes a picture of each listed screen, as the share menu shows them.
/// On Linux, X11 lists them: a private X server, as from `env -u
/// WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 xvfb-run`, with a window as the
/// next test says.
#[test]
#[ignore = "needs a desktop where Icebreak lists what to share"]
fn glances_at_the_listed_screens() {
    let screens: Vec<u64> = shareable()
        .into_iter()
        .filter_map(|listed| match listed.source {
            Source::Display(id) => Some(id),
            _ => None,
        })
        .collect();
    assert!(!screens.is_empty(), "no screen");
    let job = Job::Glance {
        screens: screens.clone(),
        windows: vec![],
        width: 320,
        height: 180,
    };
    let (input, mut feed) = std::io::pipe().unwrap();
    writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
    let mut reports = vec![];
    serve(Box::new(BufReader::new(input)), &mut |report| {
        reports.push(report);
    });
    let pictured: Vec<u64> = reports
        .iter()
        .filter_map(|report| match report {
            Report::Screen {
                id,
                window: false,
                width,
                height,
                rgba,
                ..
            } => {
                eprintln!("screen {id}: {width}x{height}");
                assert!(*width <= 320 && *height <= 180);
                assert_eq!(rgba.len(), (width * height * 4) as usize);
                Some(*id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(pictured, screens);
    assert_eq!(reports.last(), Some(&Report::Ended { error: None }));
}

/// Lists what there is to share, shares the first screen and the first
/// window for a moment each, then switches from the screen to the window.
/// Under Xvfb, as above, it needs a window with a title that a window
/// manager lists (`_NET_CLIENT_LIST`), and a GPU that encodes a share.
#[test]
#[ignore = "needs a desktop where Icebreak lists what to share"]
fn shares_a_listed_screen_and_window() {
    let listed = shareable();
    eprintln!("{listed:#?}");
    let first = |window: bool| {
        listed
            .iter()
            .find(|listed| matches!(listed.source, Source::Window(_)) == window)
            .map(|listed| listed.source.clone())
    };
    let sources = [
        first(false).expect("no screen"),
        first(true).expect("no window"),
    ];
    for source in sources.clone() {
        let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
        let job = Job::Share {
            audio: StreamAudio::All,
            source: source.clone(),
            hide_cursor: false,
            frames: frames.path().unwrap(),
            width: PREVIEW_WIDTH,
            height: PREVIEW_HEIGHT,
            fps: 30,
            ceiling: Default::default(),
            effort: Effort::Light,
            hardware: false,
            gpu_effort: Effort::Light,
            enhanced_preview: false,
            gpu: None,
            engines: None,
        };
        let (input, mut feed) = std::io::pipe().unwrap();
        writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
        let (sender, reports) = std::sync::mpsc::channel();
        let serving = std::thread::spawn(move || {
            serve(Box::new(BufReader::new(input)), &mut |report| {
                sender.send(report).unwrap();
            });
        });
        assert_eq!(reports.recv().unwrap(), Report::Ready);
        let sharing = reports
            .iter()
            .find(|report| !matches!(report, Report::Engines(_)))
            .unwrap();
        eprintln!("{source:?}: {sharing:?}");
        assert!(matches!(sharing, Report::Sharing { .. }), "{sharing:?}");
        writeln!(feed, "stop").unwrap();
        serving.join().unwrap();
        // The size may change as capture settles.
        let ended = reports
            .iter()
            .find(|report| matches!(report, Report::Ended { .. }));
        assert_eq!(ended, Some(Report::Ended { error: None }));
    }
    // Switching to the window while the screen is shared.
    let [screen, window] = sources;
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let job = Job::Share {
        audio: StreamAudio::All,
        source: screen,
        hide_cursor: true,
        frames: frames.path().unwrap(),
        width: PREVIEW_WIDTH,
        height: PREVIEW_HEIGHT,
        fps: 30,
        ceiling: Default::default(),
        effort: Effort::Light,
        hardware: false,
        gpu_effort: Effort::Light,
        enhanced_preview: false,
        gpu: None,
        engines: None,
    };
    let (input, mut feed) = std::io::pipe().unwrap();
    writeln!(feed, "{}", serde_json::to_string(&job).unwrap()).unwrap();
    let (sender, reports) = std::sync::mpsc::channel();
    let serving = std::thread::spawn(move || {
        serve(Box::new(BufReader::new(input)), &mut |report| {
            sender.send(report).unwrap();
        });
    });
    assert_eq!(reports.recv().unwrap(), Report::Ready);
    let shared = reports
        .iter()
        .find(|report| !matches!(report, Report::Engines(_)))
        .unwrap();
    let switch = Control::Switch(window.clone());
    writeln!(feed, "{}", serde_json::to_string(&switch).unwrap()).unwrap();
    // The screen's size may still settle first.
    let switched = loop {
        let report = reports.recv_timeout(Duration::from_secs(10)).unwrap();
        if report != shared && matches!(report, Report::Sharing { .. }) {
            break report;
        }
    };
    eprintln!("{shared:?}, then {window:?}: {switched:?}");
    assert!(matches!(switched, Report::Sharing { .. }), "{switched:?}");
    assert_ne!(switched, shared);
    writeln!(feed, "stop").unwrap();
    serving.join().unwrap();
    // A window closed since it was listed.
    let frames = Frames::create(16, 16).unwrap();
    let gone = Job::Share {
        audio: StreamAudio::All,
        source: Source::Window(u64::MAX),
        hide_cursor: false,
        frames: frames.path().unwrap(),
        width: 16,
        height: 16,
        fps: 1,
        ceiling: Default::default(),
        effort: Effort::Light,
        hardware: false,
        gpu_effort: Effort::Light,
        enhanced_preview: false,
        gpu: None,
        engines: None,
    };
    let mut reports = Vec::new();
    let input = format!("{}\n", serde_json::to_string(&gone).unwrap());
    serve(Box::new(std::io::Cursor::new(input)), &mut |report| {
        if !matches!(report, Report::Engines(_)) {
            reports.push(report);
        }
    });
    assert_eq!(
        reports,
        [
            Report::Ready,
            Report::Ended {
                error: Some("That window is gone.".into())
            }
        ]
    );
}
