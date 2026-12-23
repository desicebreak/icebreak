use super::*;

#[test]
fn frames_pass_from_writer_to_reader() {
    let frames = Frames::create(4, 2).unwrap();
    let path = frames.path().unwrap();
    let mut writer = Writer::open(&path).unwrap();
    frames.unlink();
    assert!(frames.path().is_none());
    if cfg!(not(windows)) {
        assert!(!path.exists());
    }
    assert!(frames.take(|_, _, _| ()).is_none(), "nothing yet");
    assert!(writer.fits(2, 4) && !writer.fits(5, 2));
    assert!(writer.taken(), "nothing shown yet to wait for");

    writer.write(2, 1, |pixels| pixels.fill(1));
    assert!(!writer.taken());
    writer.write(4, 2, |pixels| pixels.fill(2));
    let newest = frames.take(|width, height, pixels| (width, height, pixels.to_vec()));
    assert_eq!(newest, Some((4, 2, vec![2; 32])), "only the newest");
    assert!(writer.taken());
    assert!(frames.take(|_, _, _| ()).is_none(), "taken once");

    // Many frames while the UI holds one: it never sees a partial frame.
    for value in 3..10 {
        writer.write(1, 1, |pixels| pixels.fill(value));
    }
    assert_eq!(
        frames.take(|_, _, pixels| pixels.to_vec()),
        Some(vec![9; 4])
    );

    // A video's frames carry their time.
    writer.write_timed(1, 1, 1234, |pixels| pixels.fill(0));
    assert_eq!(frames.take_timed(|_, _, _| ()), Some(((), 1234)));

    drop((writer, frames));
    assert!(!path.exists(), "gone once both let go");
}

#[test]
fn a_threads_frames_share_the_memory_without_a_file() {
    static TOLD: AtomicU32 = AtomicU32::new(0);
    let told = || {
        TOLD.fetch_add(1, Ordering::Relaxed);
    };
    let (frames, mut writer) = Frames::shared(4, 2, Some(told)).unwrap();
    assert!(frames.path().is_none(), "no file to open");
    frames.unlink();
    let mut wrote = 0;
    writer.write(4, 2, |pixels| {
        pixels.fill(7);
        wrote = pixels.as_ptr().addr();
    });
    assert_eq!(TOLD.load(Ordering::Relaxed), 1, "the UI is woken");
    let read = frames.take(|_, _, pixels| (pixels.as_ptr().addr(), pixels.to_vec()));
    assert_eq!(read, Some((wrote, vec![7; 32])), "the very pixels written");
    // The writer outliving the window keeps the memory.
    drop(frames);
    writer.write(4, 2, |pixels| pixels.fill(1));
}

/// The UI's size for the frames: the largest a draw asked for lately,
/// then a smaller one once nothing has asked for the larger in a while.
#[test]
fn the_writer_learns_the_size_the_ui_draws_at() {
    let frames = Frames::create(64, 64).unwrap();
    let writer = Writer::open(&frames.path().unwrap()).unwrap();
    assert_eq!(writer.wanted(), None, "nothing drawn yet");
    frames.want(40, 30);
    assert_eq!(writer.wanted(), Some((40, 30)));
    frames.want(20, 15);
    assert_eq!(writer.wanted(), Some((40, 30)), "another, smaller tile");
    frames.want(50, 10);
    assert_eq!(writer.wanted(), Some((50, 30)), "wider, not as tall");
    *frames.wish.lock().unwrap() = Some(((50, 30), Instant::now() - WISH_HOLDS));
    frames.want(20, 15);
    assert_eq!(writer.wanted(), Some((20, 15)), "the large one went");
}

/// Frames the UI leaves untaken count as unseen a while after the first
/// of them, however often more come; once it takes one, the wait starts
/// again.
#[test]
fn frames_left_untaken_go_unseen_however_often_they_come() {
    let frames = Frames::create(4, 2).unwrap();
    let mut writer = Writer::open(&frames.path().unwrap()).unwrap();
    writer.write(4, 2, |_| {});
    assert!(!writer.unseen(), "just written");
    writer.written = writer.written.map(|written| written - UNSEEN_AFTER);
    writer.write(4, 2, |_| {});
    assert!(writer.unseen(), "a newer one keeps the wait's start");
    assert!(frames.take(|_, _, _| ()).is_some());
    writer.write(4, 2, |_| {});
    assert!(!writer.unseen(), "taken, the wait starts again");
}
