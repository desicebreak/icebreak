use super::*;

#[test]
fn previews_what_it_sends_at_a_smaller_size() {
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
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
        effort: Effort::Light,
        hardware: None,
        enhanced_preview: false,
        next_local_preview: None,
        preview_scratch: Vec::new(),
        started: Instant::now(),
        streaming: false,
        preview_due: None,
        thumbnail: None,
        lost: None,
        captured: None,
    };
    // A 1080p picture, mid-grey: luma and chroma halfway.
    let (share_width, share_height) = Resolution::P1080.bounds();
    let mut picture = I420Buffer::new(share_width, share_height);
    let (y, u, v) = picture.data_mut();
    y.fill(126);
    u.fill(128);
    v.fill(128);
    sink.frame(&picture).unwrap();
    let (width, height, first) = frames
        .take(|width, height, pixels| (width, height, pixels[..4].to_vec()))
        .unwrap();
    assert_eq!((width, height), (PREVIEW_WIDTH, PREVIEW_HEIGHT));
    assert!(
        first[..3].iter().all(|&level| level.abs_diff(128) < 4),
        "{first:?}"
    );
    assert_eq!(first[3], 255);

    frames.want(320, 180);
    sink.frame(&picture).unwrap();
    assert_eq!(frames.take(|w, h, _| (w, h)), Some((320, 180)));

    let frames = Frames::create(share_width, share_height).unwrap();
    frames.want(320, 180);
    sink.writer = Writer::open(&frames.path().unwrap()).unwrap();
    sink.fps = 60;
    let now = Instant::now();
    assert!(sink.local_preview_due(now));
    assert!(!sink.local_preview_due(now + Duration::from_millis(17)));
    assert!(sink.local_preview_due(now + Duration::from_millis(34)));

    sink.enhanced_preview = true;
    assert!(sink.local_preview_due(now + Duration::from_millis(51)));
    sink.frame(&picture).unwrap();
    assert_eq!(
        frames.take(|w, h, _| (w, h)),
        Some((320, 180)),
        "at the size the window draws it"
    );
    frames.want(2560, 1440);
    sink.frame(&picture).unwrap();
    assert_eq!(
        frames.take(|w, h, _| (w, h)),
        Some((share_width, share_height)),
        "past 720p, up to the stream's size"
    );
}

/// A preview the window has left untaken for a while, because it isn't
/// on screen, isn't replaced: the frames after it skip the preview until
/// the window takes it. One it's only slow to take is.
#[test]
fn previews_only_what_the_window_takes() {
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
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
        effort: Effort::Light,
        hardware: None,
        enhanced_preview: false,
        next_local_preview: None,
        preview_scratch: Vec::new(),
        started: Instant::now(),
        streaming: false,
        preview_due: None,
        thumbnail: None,
        lost: None,
        captured: None,
    };
    let mut grey = |level: u8| {
        let mut picture = I420Buffer::new(PREVIEW_WIDTH, PREVIEW_HEIGHT);
        let (y, u, v) = picture.data_mut();
        y.fill(level);
        u.fill(128);
        v.fill(128);
        sink.frame(&picture).unwrap();
    };
    let level = || frames.take(|_, _, pixels| pixels[0]);
    grey(16);
    grey(235);
    let light = level().unwrap();
    assert!(light > 248, "the newest while the window keeps up: {light}");
    grey(16);
    std::thread::sleep(Duration::from_millis(300));
    grey(235);
    let dark = level().unwrap();
    assert!(dark < 8, "the one it left, not the one after it: {dark}");
    grey(235);
    let light = level().unwrap();
    assert!(light > 248, "a new one once the window took it: {light}");
}

#[test]
fn changes_stream_audio_without_switching_or_stopping_video() {
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    let (controls, received) = channel::channel();
    let mut sink = Sink {
        writer: Writer::open(&frames.path().unwrap()).unwrap(),
        controls: received,
        server: None,
        sound: StreamAudio::All,
        audio_error: None,
        video: None,
        bounds: Resolution::Source.bounds(),
        fps: 30,
        effort: Effort::Light,
        hardware: None,
        enhanced_preview: false,
        next_local_preview: None,
        preview_scratch: Vec::new(),
        started: Instant::now(),
        streaming: false,
        preview_due: None,
        thumbnail: None,
        lost: None,
        captured: None,
    };
    for audio in [StreamAudio::Off, StreamAudio::Window(42), StreamAudio::All] {
        controls.send(Control::Audio(audio.clone())).unwrap();
        assert_eq!(
            sink.check(&mut |_| {}).unwrap(),
            None,
            "audio never switches video"
        );
        assert_eq!(
            sink.sound, audio,
            "applies before the server is connected too"
        );
        let picture = I420Buffer::new(320, 180);
        sink.frame(&picture).unwrap();
        assert!(frames.take(|width, height, _| (width, height)).is_some());
    }
}

#[test]
fn switches_to_the_last_source_asked_for() {
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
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
        effort: Effort::Light,
        hardware: None,
        enhanced_preview: false,
        next_local_preview: None,
        preview_scratch: Vec::new(),
        started: Instant::now(),
        streaming: false,
        preview_due: None,
        thumbnail: None,
        lost: None,
        captured: None,
    };
    let mut report = |_| {};
    assert_eq!(sink.check(&mut report).unwrap(), None);
    controls.send(Control::Switch(Source::Display(1))).unwrap();
    controls.send(Control::Switch(Source::Window(2))).unwrap();
    assert_eq!(sink.check(&mut report).unwrap(), Some(Source::Window(2)));
    assert_eq!(sink.check(&mut report).unwrap(), None);
}

#[test]
fn previews_a_stream_once_its_picture_shows() {
    let frames = Frames::create(PREVIEW_WIDTH, PREVIEW_HEIGHT).unwrap();
    frames.set_preview_paused(true);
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
        effort: Effort::Light,
        hardware: None,
        enhanced_preview: false,
        next_local_preview: None,
        preview_scratch: Vec::new(),
        started: Instant::now(),
        streaming: false,
        preview_due: Some(Instant::now()),
        thumbnail: None,
        lost: None,
        captured: None,
    };
    let (share_width, share_height) = Resolution::P1080.bounds();
    let mut picture = I420Buffer::new(share_width, share_height);
    let (y, u, v) = picture.data_mut();
    y.fill(16);
    u.fill(128);
    v.fill(128);
    sink.frame(&picture).unwrap();
    assert_eq!(sink.thumbnail, None, "not while the screen is black");
    picture.data_mut().0.fill(126);
    sink.frame(&picture).unwrap();
    let thumbnail = sink.thumbnail.take().expect("a preview");
    let jpeg = thumbnail
        .strip_prefix("data:image/jpeg;base64,")
        .map(|data| {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .unwrap()
        })
        .unwrap();
    let shown = image::load_from_memory(&jpeg).unwrap();
    assert_eq!((shown.width(), shown.height()), (512, 288));
    assert!(
        frames.take(|_, _, _| ()).is_none(),
        "the local preview is paused"
    );
    frames.set_preview_paused(false);
    sink.frame(&picture).unwrap();
    assert_eq!(
        frames.take(|width, height, _| (width, height)),
        Some((PREVIEW_WIDTH, PREVIEW_HEIGHT)),
    );
    assert_eq!(sink.thumbnail, None, "the next one comes minutes later");
}
