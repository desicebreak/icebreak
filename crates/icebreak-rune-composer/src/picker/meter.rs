//! A test control that measures a picker's pictures on screen: `gifs meter start` writes
//! down every frame the display showed, and which of its frames each GIF in
//! sight had then, for `testing/measure_gifs.py` to tell advertised frames
//! from shown ones. Off, it costs a flag's read; on, the window draws without
//! pause. It writes places and numbers, and no address or title.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    fmt::Write,
    rc::Rc,
    time::{Duration, Instant},
};

use icebreak_app_state::{Action, GifView, PickerAction};
use icebreak_rune_kit::{pictures, window::Window};
use rune::{PresentedOutcome, Tx};

use super::{
    PickerTab, WindowPicker,
    playing::{self, Place, Tile, picture, place},
};

/// How far past the view tiles are noted, as the list may scroll before the
/// frame is drawn.
const MARGIN: f32 = 400.0;

#[derive(Default)]
struct Meter {
    out: String,
    /// The GIFs whose place and delays are written.
    told: HashSet<usize>,
}

/// A frame about to be drawn.
struct Drawn {
    top: Cell<f32>,
    /// The tiles near the view, and the frame each shows.
    tiles: RefCell<HashMap<usize, Showing>>,
    /// Those it built are looked at too.
    settled: Cell<bool>,
    polled: Instant,
}

#[derive(Clone, Copy)]
enum Showing {
    /// No picture yet.
    Blank,
    /// It's here, and no element draws it.
    Unbuilt,
    /// One that doesn't move.
    Still,
    Frame(usize),
}

thread_local! {
    static METER: RefCell<Option<Meter>> = const { RefCell::new(None) };
    static ON: Cell<bool> = const { Cell::new(false) };
    static NEXT: RefCell<Option<Rc<Drawn>>> = const { RefCell::new(None) };
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    /// How long the window's thread is held at each poll, to prove the meter
    /// sees it.
    static STALL: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

/// The list was scrolled to `top`, in the frame about to be drawn.
pub(super) fn scrolled(top: f32) {
    if ON.get() {
        NEXT.with_borrow(|next| {
            if let Some(next) = next {
                next.top.set(top);
            }
        });
    }
}

/// Runs a `gifs` line of the test control file; says what was wrong with it.
pub fn control(w: &mut Window, what: &str, tx: &mut Tx) -> std::io::Result<()> {
    match what.split_once(' ').unwrap_or((what, "")) {
        ("favorites", _) => {
            if !w.picker.open {
                w.open_picker(PickerTab::Gifs);
            }
            w.dispatch(Action::Picker(PickerAction::ShowGifs(GifView::Favorites)));
        }
        ("emoji", _) if !w.picker.open => w.open_picker(PickerTab::Emoji),
        ("emoji", _) => w.switch_picker_tab(PickerTab::Emoji),
        ("stickers", _) if !w.picker.open => w.open_picker(PickerTab::Stickers),
        ("stickers", _) => w.switch_picker_tab(PickerTab::Stickers),
        ("close", _) => w.close_picker(),
        // To this share of the way down.
        ("jump", to) => {
            let mut end = 0.0_f32;
            playing::tiles(w, 0.0, f32::MAX, &mut |tile| {
                end = end.max(tile.y + tile.height);
            });
            let end = (end - place().tall).max(0.0);
            let to = to.parse::<f32>().unwrap_or(0.0).clamp(0.0, 1.0) * end;
            tx.scroll_to_instant(playing::list(w), 0.0, to);
        }
        ("stall", ms) => STALL.set(Duration::from_millis(ms.parse().unwrap_or(0))),
        ("meter", "start") => {
            METER.set(Some(Meter::default()));
            START.set(Some(Instant::now()));
            ON.set(true);
        }
        ("meter", path) => {
            ON.set(false);
            NEXT.set(None);
            if let Some(meter) = METER.take() {
                std::fs::write(path, meter.out)?;
            }
        }
        _ => return Err(std::io::Error::other("unknown gifs control")),
    }
    Ok(())
}

fn showing(w: &Window, src: &str) -> Showing {
    let Some(picture) = picture(w, src) else {
        return Showing::Blank;
    };
    match &picture.animation {
        Some(moves) if moves.delays.len() > 1 => {
            pictures::frame_shown(picture).map_or(Showing::Unbuilt, Showing::Frame)
        }
        _ => Showing::Still,
    }
}

/// Notes what the next frame draws, and has it say when it was shown.
pub fn frame(w: &Window, tx: &mut Tx) {
    if !ON.get() {
        return;
    }
    let polled = Instant::now();
    std::thread::sleep(STALL.get());
    // The window is still as the last frame drew it.
    if let Some(last) = NEXT.take() {
        settle(w, &last);
    }
    let mut tiles = HashMap::new();
    near(w, place().top, &mut |tile| {
        tiles.insert(tile.at, showing(w, tile.src));
    });
    let drawn = Rc::new(Drawn {
        top: Cell::new(place().top),
        tiles: RefCell::new(tiles),
        settled: Cell::new(false),
        polled,
    });
    NEXT.set(Some(drawn.clone()));
    tx.after_presented(move |w: &mut Window, outcome, tx| {
        if let PresentedOutcome::Presented(at) = outcome {
            shown(w, &drawn, at.unwrap_or_else(Instant::now));
        }
        tx.live_only();
    });
}

/// The tiles in or near the view at `top`.
fn near(w: &Window, top: f32, each: &mut dyn FnMut(Tile<'_>)) {
    playing::tiles(w, top - MARGIN, top + place().tall + MARGIN, each);
}

/// Looks at the tiles that weren't there as the frame was polled for: one a
/// jump brought, and one built for it. To be done before the next is built.
fn settle(w: &Window, drawn: &Drawn) {
    if drawn.settled.replace(true) {
        return;
    }
    let mut tiles = drawn.tiles.borrow_mut();
    near(w, drawn.top.get(), &mut |tile| {
        let showing_then = tiles.entry(tile.at).or_insert(Showing::Blank);
        if matches!(showing_then, Showing::Blank | Showing::Unbuilt) {
            *showing_then = showing(w, tile.src);
        }
    });
}

fn shown(w: &Window, drawn: &Drawn, at: Instant) {
    settle(w, drawn);
    let Some(start) = START.get() else {
        return;
    };
    METER.with_borrow_mut(|meter| {
        let Some(Meter { out, told }) = meter else {
            return;
        };
        let view = Place {
            top: drawn.top.get(),
            ..place()
        };
        let mut line = format!(
            "F {} {} {:.1} {:.1}",
            (at - start).as_micros(),
            (drawn.polled - start).as_micros(),
            view.top,
            view.tall,
        );
        near(w, view.top, &mut |tile| {
            if !tile.in_view(view, 0.0) {
                return;
            }
            let tiles = drawn.tiles.borrow();
            let showing = tiles.get(&tile.at).copied().unwrap_or(Showing::Blank);
            let moves = picture(w, tile.src).and_then(|picture| picture.animation.as_ref());
            if let Some(moves) = moves
                && told.insert(tile.at)
            {
                let delays: Vec<_> = moves.delays.iter().map(u32::to_string).collect();
                let _ = writeln!(out, "G {} {} {}", tile.at, moves.plays, delays.join(","));
            }
            let _ = match showing {
                Showing::Blank => write!(line, " {}:b", tile.at),
                Showing::Unbuilt => write!(line, " {}:u", tile.at),
                Showing::Still => write!(line, " {}:s", tile.at),
                Showing::Frame(frame) => write!(line, " {}:{frame}", tile.at),
            };
        });
        let _ = writeln!(out, "{line}");
    });
}
