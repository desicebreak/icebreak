use super::*;

fn first(buffer: &dyn FrameBuffer) -> u8 {
    (buffer as &dyn Any)
        .downcast_ref::<Plain>()
        .map_or(0, |plain| plain.pixels[0])
}

#[test]
fn the_newest_frame_shows_and_buffers_come_round_again() {
    let feed = Feed::new();
    assert_eq!(feed.size_for(1280, 720), None, "not on screen");
    feed.show_at(Some((320, 240)));
    assert_eq!(feed.size_for(1280, 720), Some((320, 180)));
    assert!(feed.take(first).is_none());
    feed.write(2, 2, |pixels| pixels.fill(1));
    feed.write(2, 2, |pixels| pixels.fill(2));
    assert_eq!(feed.take(first), Some(2), "only the newest");
    assert!(feed.take(first).is_none(), "taken once");
    for value in 3..20 {
        feed.write(2, 2, |pixels| pixels.fill(value));
        assert_eq!(feed.take(first), Some(value));
    }
    assert!(feed.lock().made <= BUFFERS, "{} buffers", feed.lock().made);
    // Off screen, the buffers go.
    feed.show_at(None);
    assert_eq!(feed.lock().made, 0);
    assert!(feed.lock().shown.is_none());
}

#[test]
fn a_watched_feed_says_when_its_size_changes() {
    let shown = Arc::new(tokio::sync::Notify::new());
    let feed = Feed::watched(shown.clone());
    let told = || futures_util::FutureExt::now_or_never(shown.notified()).is_some();
    feed.show_at(None);
    assert!(!told(), "nothing changed");
    feed.show_at(Some((320, 180)));
    assert!(told());
    feed.show_at(Some((320, 180)));
    assert!(!told(), "the same size");
    feed.show_at(None);
    assert!(told(), "scrolled away");
    feed.show_large(true);
    assert!(told(), "in focus");
    feed.show_large(true);
    assert!(!told(), "still in focus");
}

#[test]
fn each_frame_made_wakes_the_ui() {
    use std::sync::atomic::AtomicUsize;
    static WAKES: AtomicUsize = AtomicUsize::new(0);
    set_frame_wake(|| {
        WAKES.fetch_add(1, Ordering::Relaxed);
    });
    let feed = Feed::new();
    let before = WAKES.load(Ordering::Relaxed);
    feed.write(2, 2, |pixels| pixels.fill(1));
    assert!(WAKES.load(Ordering::Relaxed) > before);
    assert!(feed.take(|_| ()).is_some(), "the frame is there to take");
}

#[test]
fn a_new_size_replaces_the_buffers() {
    let feed = Feed::new();
    feed.write(2, 2, |pixels| pixels.fill(1));
    feed.write(4, 2, |pixels| {
        assert_eq!(pixels.len(), 32);
        pixels.fill(5);
    });
    assert_eq!(feed.take(|buffer| buffer.size()), Some((4, 2)));
}

#[test]
fn converts_and_scales_to_rgba() {
    // A 4 by 2 mid-grey picture, shown at 2 by 2.
    let (y, u, v) = ([126u8; 8], [128u8; 2], [128u8; 2]);
    let picture = I420 {
        width: 4,
        height: 2,
        y: &y,
        u: &u,
        v: &v,
        strides: [4, 2, 2],
    };
    let (mut scratch, mut rgba) = (vec![], vec![0; 16]);
    picture.to_rgba(&mut scratch, &mut rgba, 2, 2);
    assert!(
        rgba.chunks(4)
            .all(|pixel| pixel[0].abs_diff(128) < 4 && pixel[3] == 255),
        "{rgba:?}"
    );
    assert_eq!(fit(1920, 1080, (640, 640)), (640, 360));
}

#[test]
fn turns_pictures_upright() {
    // 3 by 2, pixels numbered across then down:
    //   0 1 2
    //   3 4 5
    let pixels: Vec<u8> = (0..6u8).flat_map(|n| [n, 0, 0, 255]).collect();
    let turned = |turns| {
        let mut upright = vec![0; 24];
        turn_quarter(&pixels, 3, 2, turns, &mut upright);
        upright.chunks(4).map(|pixel| pixel[0]).collect::<Vec<_>>()
    };
    // A quarter clockwise, 2 by 3:  3 0 / 4 1 / 5 2.
    assert_eq!(turned(1), [3, 0, 4, 1, 5, 2]);
    // Three quarters:  2 5 / 1 4 / 0 3.
    assert_eq!(turned(3), [2, 5, 1, 4, 0, 3]);
    assert_eq!(
        Turn {
            turns: 1,
            flip: false
        }
        .upright(1280, 720),
        (720, 1280)
    );
    assert_eq!(
        Turn {
            turns: 2,
            flip: true
        }
        .upright(1280, 720),
        (1280, 720)
    );
}

/// A picture sent on its side shows upright, at the size the upright
/// picture fits the tile, and upside down or flipped as it says.
#[test]
fn a_turning_sink_shows_pictures_upright() {
    // 4 by 2, the left half dark and the right light.
    let y = [16, 16, 235, 235, 16, 16, 235, 235];
    let (u, v) = ([128u8; 2], [128u8; 2]);
    let picture = I420 {
        width: 4,
        height: 2,
        y: &y,
        u: &u,
        v: &v,
        strides: [4, 2, 2],
    };
    let shown = |turn: Turn| {
        let feed = Feed::new();
        feed.show_at(Some((40, 40)));
        feed.turning_sink(false)(&picture, turn);
        feed.take(|buffer| {
            let plain = (buffer as &dyn Any).downcast_ref::<Plain>().unwrap();
            let (width, _) = plain.size;
            let light = |x: u32, y: u32| plain.pixels[((y * width + x) * 4) as usize] > 128;
            (plain.size, light(0, 0), light(width - 1, plain.size.1 - 1))
        })
        .unwrap()
    };
    let turns = |turns| Turn { turns, flip: false };
    assert_eq!(shown(turns(0)), ((4, 2), false, true), "as it came");
    // Clockwise, the left goes on top.
    assert_eq!(shown(turns(1)), ((2, 4), false, true), "a quarter");
    assert_eq!(shown(turns(2)), ((4, 2), true, false), "upside down");
    assert_eq!(shown(turns(3)), ((2, 4), true, false), "three quarters");
    assert_eq!(
        shown(Turn {
            turns: 0,
            flip: true
        }),
        ((4, 2), true, false),
        "flipped"
    );
}

#[test]
fn a_feed_on_the_gpu_hands_out_its_frames() {
    let frames = Arc::new(crate::frames::Frames::create(16, 16).unwrap());
    let feed = Feed::watched_on_gpu(Arc::default(), Arc::clone(&frames));
    assert!(Arc::ptr_eq(&feed.gpu_frames().unwrap(), &frames));
    assert!(Feed::new().gpu_frames().is_none());
}
