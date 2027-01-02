//! Frames decoded ahead of when they show, on threads of their own: the
//! window's only takes the one that's due, so a slow one holds up neither
//! the scroll nor the other pictures playing.

use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use icebreak_model::chat::{FrameSource, Frames};

/// How long a decoding thread waits for more before it ends.
const IDLE: Duration = Duration::from_secs(5);
/// The time a playing picture's frames kept ready last.
const AHEAD_MS: u32 = 120;
/// How many that is at the least, and the most.
const READY: (usize, usize) = (3, 8);
/// How many are ready of a picture about to come into view.
pub(super) const PRIMED: usize = 2;

/// One picture's frames, from its first on and around again.
pub(super) struct Reel {
    source: FrameSource,
    /// How long its frames show, the shortest of them.
    each: Duration,
    state: Mutex<State>,
    filled: Condvar,
}

/// Frames decoded, each with its place in the animation.
type Ready = VecDeque<(usize, Vec<u8>)>;

/// What puts the picture's own first frame where it's drawn.
type Fill = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct State {
    first: Option<Fill>,
    /// It's in view without even that one.
    bare: bool,
    /// A thread is at it.
    filling: bool,
    /// Where the decoding is; away while a thread decodes one.
    frames: Option<Frames>,
    /// Decoded and not shown yet.
    ready: Ready,
    /// The place of the next one decoded.
    next: usize,
    /// How many to have ready; none while the picture is out of view.
    want: usize,
    /// When the last of those ready is over, with none decoded meanwhile.
    runs_out: Option<Instant>,
    /// How often it rested: a frame decoded meanwhile is for nobody.
    turn: u32,
    /// In the queue, or being decoded.
    queued: bool,
    /// The window asked for one that wasn't ready.
    awaited: bool,
    /// Its file gives no frames.
    broken: bool,
}

/// What [`Reel::take`] has for the window.
pub(super) enum Next {
    Frame(usize, Vec<u8>),
    /// It's still being decoded; the window is woken once it's there.
    Late,
    Broken,
}

impl State {
    /// Whether there's something for a thread to do.
    fn wants(&self) -> bool {
        self.first.is_some() || (!self.broken && self.ready.len() < self.want)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Reel {
    pub fn new(source: FrameSource, delays: &[u32]) -> Arc<Self> {
        let shortest = delays.iter().copied().min().unwrap_or(100).max(1);
        Arc::new(Self {
            source,
            each: Duration::from_millis(shortest.into()),
            state: Mutex::default(),
            filled: Condvar::new(),
        })
    }

    /// How many frames are kept ready while it plays.
    pub fn playing(&self) -> usize {
        let each = self.each.as_millis() as u32;
        (AHEAD_MS.div_ceil(each) as usize).clamp(READY.0, READY.1)
    }

    /// Has the picture's first frame filled in once it's asked for.
    pub fn first(&self, fill: Fill) {
        lock(&self.state).first = Some(fill);
    }

    /// Nobody draws the picture any more: what's queued for it isn't done.
    pub fn close(&self) {
        lock(&self.state).first = None;
        self.rest();
    }

    /// Asks for the first frame, which shows in `within`; at once goes before
    /// every other picture's.
    pub fn queue_first(self: &Arc<Self>, within: Duration) {
        let mut state = lock(&self.state);
        if state.first.is_some() {
            state.bare = within.is_zero();
            let by = Instant::now() + within;
            state.runs_out = Some(state.runs_out.map_or(by, |at| at.min(by)));
            self.ask(state);
        }
    }

    /// Fills the first frame in here, or waits for the thread that's at it.
    pub fn fill_first(&self) {
        let mut state = lock(&self.state);
        if let Some(fill) = state.first.take() {
            drop(state);
            return fill();
        }
        while state.filling {
            let woken = self.filled.wait(state);
            state = woken.unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// Has `want` frames ready from now on; the first of them shows in
    /// `within`.
    pub fn want(self: &Arc<Self>, want: usize, within: Duration) {
        let mut state = lock(&self.state);
        state.want = want;
        let ready = state.ready.len() as u32;
        state.runs_out = Some(Instant::now() + within + self.each * ready);
        self.ask(state);
    }

    /// Lets go of the decoder and what's ready, to start again from the
    /// first frame.
    pub fn rest(&self) {
        let mut state = lock(&self.state);
        state.want = 0;
        state.next = 0;
        state.turn += 1;
        let spent = (std::mem::take(&mut state.ready), state.frames.take());
        drop(state);
        if spent.1.is_some() || !spent.0.is_empty() {
            let mut queue = lock(&QUEUE);
            queue.spent.push(spent);
            queue.call();
        }
    }

    /// The frame that's due.
    pub fn take(self: &Arc<Self>) -> Next {
        let mut state = lock(&self.state);
        let next = state.ready.pop_front();
        state.awaited = next.is_none() && !state.broken;
        let broken = state.broken;
        let ready = state.ready.len() as u32 + u32::from(next.is_some());
        state.runs_out = Some(Instant::now() + self.each * ready);
        self.ask(state);
        match next {
            Some((at, rgba)) => Next::Frame(at, rgba),
            None if broken => Next::Broken,
            None => Next::Late,
        }
    }

    fn ask(self: &Arc<Self>, mut state: MutexGuard<'_, State>) {
        if !state.queued && state.wants() {
            state.queued = true;
            drop(state);
            queue(self.clone());
        }
    }

    /// Decodes one more; whether another is wanted after it.
    fn decode(&self) -> bool {
        let mut state = lock(&self.state);
        if let Some(fill) = state.first.take() {
            state.filling = true;
            drop(state);
            fill();
            let mut state = lock(&self.state);
            state.filling = false;
            self.filled.notify_all();
            state.queued = state.wants();
            return state.queued;
        }
        if !state.wants() {
            state.queued = false;
            return false;
        }
        let (mut frames, mut at) = (state.frames.take(), state.next);
        let turn = state.turn;
        drop(state);
        // The first is the picture's own, which shows already.
        let opening = frames.is_none() && at == 0;
        let mut frame = frames.as_mut().and_then(Iterator::next);
        if frame.is_none() {
            let mut again = self.source.open();
            at = 0;
            frame = again.next();
            if opening && frame.is_some() {
                at = 1;
                frame = again.next();
            }
            frames = Some(again);
        }
        let mut state = lock(&self.state);
        if state.turn != turn {
            state.queued = state.wants();
            return state.queued;
        }
        state.frames = frames;
        match frame {
            Some(rgba) => {
                state.ready.push_back((at, rgba));
                state.next = at + 1;
                state.runs_out = state.runs_out.map(|at| at + self.each);
            }
            None => state.broken = true,
        }
        let awaited = std::mem::take(&mut state.awaited);
        let more = state.wants();
        state.queued = more;
        drop(state);
        if awaited {
            icebreak_model::picture::frame_made();
        }
        more
    }

    /// What it waits behind: a first frame in view comes before any that
    /// follows one, then the one that runs out first.
    fn place(&self) -> (bool, Option<Instant>) {
        let state = lock(&self.state);
        (!(state.bare && state.first.is_some()), state.runs_out)
    }
}

/// The reels with frames to decode, and how many threads do.
struct Queue {
    waiting: Vec<Arc<Reel>>,
    /// Decoders and frames to let go of: freeing a screen of them takes
    /// milliseconds, which the window's thread hasn't got.
    spent: Vec<(Ready, Option<Frames>)>,
    threads: usize,
    idle: usize,
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue {
    waiting: Vec::new(),
    spent: Vec::new(),
    threads: 0,
    idle: 0,
});
static MORE: Condvar = Condvar::new();

/// Two thirds of the processor at the most, for the pictures a scroll brings
/// by the dozen; a screen of them playing takes one core or so.
fn most_threads() -> usize {
    // Asking reads the limits of each control group the process is in.
    static MOST: LazyLock<usize> = LazyLock::new(|| {
        std::thread::available_parallelism().map_or(2, |cores| (cores.get() * 2 / 3).clamp(1, 16))
    });
    *MOST
}

fn queue(reel: Arc<Reel>) {
    let mut queue = lock(&QUEUE);
    queue.waiting.push(reel);
    queue.call();
}

impl Queue {
    /// Has a thread look, a new one when all are busy.
    fn call(&mut self) {
        if self.idle > 0 {
            MORE.notify_one();
        } else if self.threads < most_threads() {
            let started = std::thread::Builder::new()
                .name("icebreak-frames".into())
                .spawn(work);
            match started {
                Ok(_) => self.threads += 1,
                Err(error) => tracing::warn!(%error, "could not start a thread to decode frames"),
            }
        }
    }
}

fn work() {
    let mut queue = lock(&QUEUE);
    loop {
        let next = soonest(&queue.waiting);
        let bare = next.is_some_and(|(_, bare)| bare);
        if !bare && let Some(spent) = queue.spent.pop() {
            drop(queue);
            drop(spent);
            queue = lock(&QUEUE);
            continue;
        }
        if let Some((at, _)) = next {
            let reel = queue.waiting.swap_remove(at);
            drop(queue);
            let more = reel.decode();
            queue = lock(&QUEUE);
            if more {
                queue.waiting.push(reel);
            }
            continue;
        }
        queue.idle += 1;
        let (woken, waited) = MORE
            .wait_timeout(queue, IDLE)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        queue = woken;
        queue.idle -= 1;
        if waited.timed_out() && queue.waiting.is_empty() && queue.spent.is_empty() {
            queue.threads -= 1;
            if queue.threads == 0 {
                // As much as makes the heap worth giving back.
                icebreak_memory::used(2048, 2048);
            }
            return;
        }
    }
}

/// Where the one to do next waits, and whether it's in view without a frame.
fn soonest(waiting: &[Arc<Reel>]) -> Option<(usize, bool)> {
    let places = waiting.iter().map(|reel| reel.place());
    let (at, (follows, _)) = places.enumerate().min_by_key(|(_, place)| *place)?;
    Some((at, !follows))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A GIF of `count` frames of 50 ms, each one shade: its place's.
    fn source(count: u8) -> (FrameSource, Vec<u32>) {
        let mut gif = b"GIF89a\x02\x00\x02\x00\x00\x00\x00".to_vec();
        for shade in (0..count).map(|at| at * 20) {
            gif.extend(b"\x21\xf9\x04\x00\x05\x00\x00\x00");
            // Two colours of its own, both the shade.
            gif.extend(b"\x2c\x00\x00\x00\x00\x02\x00\x02\x00\x80");
            gif.extend([shade; 6]);
            gif.extend(b"\x02\x03\x04\x80\x02\x00");
        }
        gif.push(0x3b);
        let picture = icebreak_media::decoders::decode_picture(&gif, 2, 2).unwrap();
        let delays = picture.animation.as_ref().unwrap().delays.clone();
        (picture.frame_source().unwrap(), delays)
    }

    fn taken(reel: &Arc<Reel>) -> (usize, Vec<u8>) {
        for _ in 0..2000 {
            match reel.take() {
                Next::Frame(at, rgba) => return (at, rgba),
                Next::Late => std::thread::sleep(Duration::from_millis(1)),
                Next::Broken => panic!("no frames"),
            }
        }
        panic!("it never came");
    }

    #[test]
    fn frames_come_in_order_and_around_again_after_the_pictures_own() {
        let (source, delays) = source(4);
        let reel = Reel::new(source, &delays);
        reel.want(reel.playing(), Duration::ZERO);
        let came: Vec<_> = (0..9).map(|_| taken(&reel)).collect();
        let places: Vec<_> = came.iter().map(|(at, _)| *at).collect();
        assert_eq!(places, [1, 2, 3, 0, 1, 2, 3, 0, 1]);
        for (at, rgba) in came {
            assert_eq!(rgba[0], at as u8 * 20);
        }
    }

    #[test]
    fn a_first_frame_in_view_goes_before_those_that_follow_one() {
        let reels = [0, 1, 2].map(|_| {
            let (source, delays) = source(4);
            Reel::new(source, &delays)
        });
        let past = Instant::now().checked_sub(Duration::from_secs(1));
        // One plays late, one is near with no frame, one in view with none.
        for (reel, bare) in reels.iter().zip([None, Some(false), Some(true)]) {
            let mut state = lock(&reel.state);
            state.want = 3;
            state.bare = bare == Some(true);
            state.first = bare.map(|_| Box::new(|| ()) as Fill);
            state.runs_out = if bare.is_none() {
                past
            } else {
                Some(Instant::now())
            };
        }
        assert_eq!(soonest(&reels), Some((2, true)));
        reels[2].fill_first();
        lock(&reels[2].state).runs_out = Some(Instant::now());
        assert_eq!(soonest(&reels), Some((0, false)));
    }

    #[test]
    fn no_more_are_decoded_than_asked_for() {
        let (source, delays) = source(8);
        let reel = Reel::new(source, &delays);
        assert_eq!(reel.playing(), 3);
        reel.want(PRIMED, Duration::ZERO);
        for _ in 0..2000 {
            if !lock(&reel.state).queued {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(lock(&reel.state).ready.len(), PRIMED);
    }
}
