//! Plays animated pictures. Each has one Rune handle that the elements
//! drawing it hold, and [`tick`] puts the frame that's due into it: the
//! window draws it without building its view again, and the frames themselves
//! are decoded on other threads ([`super::reel`]).

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    sync::Arc,
    time::Duration,
};

use icebreak_model::chat::Picture;
use rune::{El, Pixels, SurfaceFit, Tx, WakeKey, el};

use super::{
    Shared, playing,
    reel::{Next, PRIMED, Reel},
};

const WAKE: WakeKey = WakeKey::new(0x616e_696d_6672);
/// How long one nothing draws is kept.
const IDLE_SECS: f64 = 1.0;
/// The same for a list's, which goes past by the hundred.
const LISTED_IDLE_SECS: f64 = 0.1;
/// The least a frame shows: a 240 Hz display's own. The decoders have already
/// slowed GIFs that ask for under 20 ms, as browsers do.
const MIN_DELAY_SECS: f64 = 1.0 / 240.0;
/// How long it's taken to be until a picture near the view comes into it:
/// those playing are decoded first.
const NEAR: Duration = Duration::from_millis(250);

struct Player {
    size: (u32, u32),
    delays: Vec<u32>,
    plays: u32,
    reel: Arc<Reel>,
    /// What's drawn: the frame at `index`. The reel fills in the first.
    pixels: Pixels,
    index: usize,
    loops: u32,
    /// When the frame is over; none while it doesn't play.
    next_at: Option<f64>,
    /// How many frames the reel was last asked to have ready.
    wanted: usize,
    finished: bool,
    rests: bool,
    /// Whether it's in view, in a list that says so ([`play`]); elsewhere it
    /// plays while an element draws it.
    in_view: Option<bool>,
    /// Its list told of it, or it was built, since the clock last ticked.
    told: bool,
    /// Its list has scrolled past it: nothing more is decoded.
    passed: bool,
    /// The tick it was last drawn at, or told of.
    seen: Option<f64>,
}

/// A frame this long after the last one isn't the next one drawn.
const NEXT_FRAME_SECS: f64 = 0.05;

/// A picture's id, and whether it's a list's: what it shows outside one goes
/// on while the list has scrolled past it.
type Key = (u64, bool);

thread_local! {
    static PLAYERS: RefCell<HashMap<Key, Player>> = RefCell::default();
    static TICKED: Cell<f64> = const { Cell::new(0.0) };
}

impl Drop for Player {
    fn drop(&mut self) {
        self.reel.close();
    }
}

impl Player {
    fn new(picture: &Picture, listed: bool) -> Option<Self> {
        let animation = picture.animation.as_ref()?;
        if animation.delays.len() < 2 {
            return None;
        }
        let pixels = Pixels::new();
        let reel = Reel::new(picture.frame_source()?, &animation.delays);
        reel.first(picture.rgba.buffer::<Shared>()?.fill(picture, &pixels));
        Some(Self {
            size: (picture.width, picture.height),
            reel,
            delays: animation.delays.clone(),
            plays: animation.plays,
            pixels,
            index: 0,
            loops: 0,
            next_at: None,
            wanted: 0,
            finished: false,
            rests: false,
            in_view: listed.then_some(false),
            told: true,
            passed: false,
            seen: None,
        })
    }

    fn delay_secs(&self) -> f64 {
        let ms = self.delays.get(self.index).copied().unwrap_or(100);
        (f64::from(ms) / 1000.0).max(MIN_DELAY_SECS)
    }

    /// Whether an element in the window draws it.
    fn drawn(&self) -> bool {
        self.pixels.source.has_active_subscribers()
    }

    /// Whether an element has it, in the window or kept to go back in.
    fn held(&self) -> bool {
        Arc::strong_count(&self.pixels.source) > 1
    }

    /// Lets go of its decoder and its frames but the one shown, while the
    /// handle stays in an element nobody sees.
    fn rest(&mut self) {
        if !self.rests {
            self.rests = true;
            self.next_at = None;
            self.wanted = 0;
            self.reel.rest();
        }
    }

    /// Starts one that rested from the first frame.
    fn wake(&mut self, picture: &Picture) {
        if !std::mem::take(&mut self.rests) {
            return;
        }
        self.finished = false;
        self.loops = 0;
        if self.index > 0
            && let Some(shared) = picture.rgba.buffer::<Shared>()
        {
            self.reel.first(shared.fill(picture, &self.pixels));
            self.index = 0;
        }
    }

    fn want(&mut self, frames: usize, within: Duration) {
        if self.wanted != frames {
            self.wanted = frames;
            self.reel.want(frames, within);
        }
    }

    /// Shows what's due at `now`; when it's to be looked at again, if the
    /// clock is what says. One that came into view after the last tick, in the
    /// frame it was for, starts at `began`.
    fn advance(&mut self, now: f64, began: f64) -> Option<f64> {
        if self.finished || self.rests {
            return None;
        }
        if self.passed {
            self.want(0, NEAR);
            return None;
        }
        if !self.in_view.unwrap_or_else(|| self.drawn()) {
            self.next_at = None;
            self.want(if self.in_view.is_some() { PRIMED } else { 0 }, NEAR);
            return None;
        }
        let due = match self.next_at {
            Some(due) => due,
            None => {
                let due = began + self.delay_secs();
                self.next_at = Some(due);
                due
            }
        };
        self.want(
            self.reel.playing(),
            Duration::from_secs_f64((due - now).max(0.0)),
        );
        if now < due {
            return Some(due);
        }
        match self.reel.take() {
            Next::Frame(at, rgba) => {
                if at == 0 {
                    self.loops = self.loops.saturating_add(1);
                    if self.plays > 0 && self.loops >= self.plays {
                        self.finish();
                        return None;
                    }
                }
                let (width, height) = self.size;
                self.pixels.set(width, height, rgba);
                self.index = at;
                // From when it was due, so that being a little late each time
                // doesn't add up; one a frame late starts over.
                let delay = self.delay_secs();
                let from = if now - due < delay { due } else { now };
                self.next_at = Some(from + delay);
                self.next_at
            }
            // The window is woken once it's decoded.
            Next::Late => None,
            Next::Broken => {
                self.finish();
                None
            }
        }
    }

    fn finish(&mut self) {
        self.finished = true;
        self.next_at = None;
        self.want(0, NEAR);
    }
}

/// Has the player of `picture`, made if it has none; none for a still, or
/// one that holds its first frame now.
fn with<T>(picture: &Picture, listed: bool, run: impl FnOnce(&mut Player) -> T) -> Option<T> {
    picture.animation.as_ref()?;
    let id = picture.rgba.buffer::<Shared>()?.id;
    if !playing::moves(id) {
        return None;
    }
    let key = (id, listed);
    PLAYERS.with_borrow_mut(|players| {
        if let Some(player) = players.get_mut(&key) {
            player.wake(picture);
            return Some(run(player));
        }
        let mut player = Player::new(picture, listed)?;
        let out = run(&mut player);
        players.insert(key, player);
        Some(out)
    })
}

/// The element that draws `picture` moving; none for a still. One `listed`
/// moves once [`play`] says it's in view.
pub(super) fn drawn(picture: &Picture, fit: SurfaceFit, listed: bool) -> Option<El> {
    let (pixels, waiting) = with(picture, listed, |player| {
        if !listed {
            player.reel.fill_first();
        }
        player.told = true;
        (
            player.pixels.clone(),
            player.next_at.is_none() && !player.finished,
        )
    })?;
    let drawn = el().pixels_fit(&pixels, fit);
    if !waiting {
        return Some(drawn);
    }
    // Starts the clock, which nothing else may in a window at rest.
    Some(drawn.on_visible_any(|visible, tx| {
        if visible {
            wake(tx);
        }
    }))
}

/// A list's `picture` is in view, or near it: one in view plays, and one near
/// has its next frames ready. To be told for each again and again, or it's
/// dropped. Says whether it starts once the clock ticks.
pub fn play(picture: &Picture, in_view: bool) -> bool {
    let starts = with(picture, true, |player| {
        player.in_view = Some(in_view);
        player
            .reel
            .queue_first(if in_view { Duration::ZERO } else { NEAR });
        player.told = true;
        !player.finished
            && if in_view {
                player.next_at.is_none()
            } else {
                player.wanted != PRIMED
            }
    });
    starts == Some(true)
}

/// Has the first frame of a list's `picture` there to draw. Those [`play`]
/// told of are filled in on several threads; this waits for what's left.
pub fn ready(picture: &Picture) {
    with(picture, true, |player| player.reel.fill_first());
}

/// Whether the picture of this id has a player.
pub(super) fn tracks(id: u64) -> bool {
    PLAYERS.with_borrow(|players| {
        players.contains_key(&(id, false)) || players.contains_key(&(id, true))
    })
}

/// Tells the handle `picture` is drawn from by.
pub(super) fn stamp(picture: &Picture, id: u64) -> u64 {
    let player = with(picture, false, |player| player.pixels.id());
    player.map_or(id << 1, |pixels| pixels << 1 | 1)
}

/// True when at least one animated picture is currently being tracked.
pub fn has_active() -> bool {
    PLAYERS.with_borrow(|players| !players.is_empty())
}

/// How many animated pictures are moving.
pub fn moving() -> usize {
    PLAYERS.with_borrow(|players| {
        let moving = players.values().filter(|player| player.next_at.is_some());
        moving.count()
    })
}

/// Which of its frames a list's `picture` shows now, when an element draws it
/// moving.
pub fn frame_shown(picture: &Picture) -> Option<usize> {
    let id = picture.rgba.buffer::<Shared>()?.id;
    PLAYERS.with_borrow(|players| {
        let player = players.get(&(id, true))?;
        player.held().then_some(player.index)
    })
}

/// Puts the frames that are due into the pictures in view, and schedules the
/// next wake on Rune's clock. Says whether the view is to be built again: not
/// for a frame, which its elements show by themselves, but once which pictures
/// move changed, for those that go back to their first frame or start.
pub fn tick(now: f64, tx: &mut Tx) -> bool {
    let changed = playing::take_change();
    let last = TICKED.replace(now);
    let began = if now - last < NEXT_FRAME_SECS {
        last
    } else {
        now
    };
    PLAYERS.with_borrow_mut(|players| {
        players.retain(|&(id, listed), player| {
            if !playing::moves(id) {
                return false;
            }
            let told = std::mem::take(&mut player.told);
            player.passed = listed && !told;
            if told || (!listed && player.drawn()) {
                player.seen = Some(now);
                // An element kept whole came back without being built again.
                if !listed && std::mem::take(&mut player.rests) {
                    player.finished = false;
                    player.loops = 0;
                }
            }
            let after = if listed { LISTED_IDLE_SECS } else { IDLE_SECS };
            let idle = now - *player.seen.get_or_insert(now) > after;
            if idle && player.held() {
                player.rest();
            }
            !idle || player.held()
        });
        if !tx.window_visible() {
            for player in players.values_mut() {
                player.next_at = None;
            }
            tx.cancel_wake(WAKE);
            return;
        }
        let due = players
            .values_mut()
            .filter_map(|player| player.advance(now, began));
        match due.min_by(f64::total_cmp) {
            Some(due) => tx.wake_at_key(WAKE, due),
            // The view that's drawn now is what has the pictures start.
            None if changed => wake(tx),
            None => tx.cancel_wake(WAKE),
        }
    });
    changed
}

/// Has the clock tick once the view is drawn: pictures held till now start
/// again though nothing else happens in the window.
pub fn wake(tx: &mut Tx) {
    tx.wake_after_key(WAKE, Duration::ZERO);
}
