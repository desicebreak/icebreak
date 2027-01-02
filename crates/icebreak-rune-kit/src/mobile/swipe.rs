//! Swiping between the conversation and Home on a touch screen: the
//! conversation is a page over Home, a finger drags it, and let go it glides
//! to the side it was swiped to (docs/client/rune.md, "Swiping").
//!
//! The page's offset is a [`Live`] value bound to it, so a finger's every
//! move shifts what is already drawn and the view isn't run again. The view
//! runs when a swipe starts, to build the page that shows from under, and
//! when the glide is over, to let go of the one that left. Nothing wakes the
//! window while nothing moves.

use std::time::Duration;

use rune::{Drag, El, Live, Phase, Spring, Tx, WakeKey, col, el, row};

use crate::{window::Window, window_mobile::Pane};

/// A swipe let go past this share of the width goes through.
const COMMIT: f32 = 0.35;
/// So does one flicked this fast, in points a second.
const FLICK: f32 = 500.0;
/// How long the page's glide to its end is given.
const GLIDE: f64 = 0.35;
const WAKE: WakeKey = WakeKey::new(0x7377_6970);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum State {
    #[default]
    Rest,
    /// A finger holds the page.
    Dragging,
    /// Let go: gliding to its end, which it reaches at `due` on Rune's
    /// clock, once a frame has told the time.
    Gliding { due: Option<f64> },
}

pub struct Swipe {
    /// Where the conversation's page is: 0 over the whole window, the
    /// width once it has left it for Home.
    x: Live<[f32; 2]>,
    state: State,
}

impl Default for Swipe {
    fn default() -> Self {
        Self {
            x: Live::new([0.0, 0.0]),
            state: State::Rest,
        }
    }
}

impl Swipe {
    /// Whether both pages show, one under the other.
    pub fn moving(&self) -> bool {
        self.state != State::Rest
    }
}

impl Window {
    /// Whether swiping moves between the pages: one column on a touch screen.
    fn swipes(&self) -> bool {
        self.compact() && self.touch()
    }

    /// Glides the conversation's page out to Home after Back closed it.
    pub fn glide_home(&mut self) {
        if !self.swipes() || self.motion_reduced() {
            return;
        }
        let width = self.mobile.layout().width;
        self.mobile.swipe.x.snap([0.0, 0.0]);
        self.mobile.swipe.x.set([width, 0.0]);
        self.mobile.swipe.state = State::Gliding { due: None };
    }

    /// Each frame: ends a glide whose time is up, and keeps a page at rest
    /// where its pane says, which a tap or a shortcut changes at once. True
    /// when the view has something new to show.
    pub fn swipe_sync(&mut self, now: f64, tx: &mut Tx) -> bool {
        let width = self.mobile.layout().width;
        let rest = match self.mobile.pane {
            Pane::Home => width,
            Pane::Conversation => 0.0,
        };
        match self.mobile.swipe.state {
            State::Rest => {
                self.mobile.swipe.x.snap([rest, 0.0]);
                false
            }
            // A turned or resized window has no finger to keep a page for.
            State::Dragging if !self.swipes() => {
                self.mobile.swipe.state = State::Rest;
                true
            }
            State::Dragging => false,
            State::Gliding { due: None } => {
                tx.wake_after_key(WAKE, Duration::from_secs_f64(GLIDE));
                self.mobile.swipe.state = State::Gliding {
                    due: Some(now + GLIDE),
                };
                false
            }
            State::Gliding { due: Some(due) } => {
                if now < due && self.swipes() {
                    return false;
                }
                self.mobile.swipe.state = State::Rest;
                self.mobile.swipe.x.snap([rest, 0.0]);
                true
            }
        }
    }

    /// A finger's horizontal drag over the page that shows.
    pub fn swipe_drag(&mut self, drag: &mut Drag, tx: &mut Tx) {
        let width = self.mobile.layout().width.max(1.0);
        // The pane stays as it was until the finger lifts.
        let forward = self.mobile.pane == Pane::Home;
        let from = if forward { width } else { 0.0 };
        match drag.phase {
            Phase::Down => {}
            Phase::Move => {
                let x = (from + drag.dx).clamp(0.0, width);
                if self.mobile.swipe.state == State::Dragging {
                    self.mobile.swipe.x.snap([x, 0.0]);
                    tx.live_only();
                } else if x == from {
                    // Toward a side with nothing on it.
                    tx.live_only();
                } else {
                    self.mobile.swipe.x.snap([x, 0.0]);
                    self.mobile.swipe.state = State::Dragging;
                }
            }
            Phase::Up => {
                if self.mobile.swipe.state != State::Dragging {
                    return;
                }
                let sign = if forward { -1.0 } else { 1.0 };
                let travel = drag.dx * sign;
                let speed = drag.velocity()[0] * sign;
                let through = !drag.cancelled()
                    && (travel > width * COMMIT || (speed > FLICK && travel > 0.0));
                let home = forward != through;
                if through {
                    self.felt_page(tx);
                }
                self.mobile.pane = if home { Pane::Home } else { Pane::Conversation };
                let end = if home { width } else { 0.0 };
                if self.motion_reduced() {
                    self.mobile.swipe.x.snap([end, 0.0]);
                    self.mobile.swipe.state = State::Rest;
                } else {
                    self.mobile.swipe.x.set([end, 0.0]);
                    self.mobile.swipe.state = State::Gliding { due: None };
                }
            }
        }
    }
}

/// `home` (the rail and the channel list, or nothing while they don't show)
/// as the page under the conversation. `covered` is whether a panel has the
/// page. As it is off a touch screen.
///
/// A tablet's wide layout has the same wrappers, so that turning it between
/// the columns and one page keeps the conversation as it was.
pub fn under(w: &Window, home: El, covered: bool) -> El {
    if !w.touch() {
        return home;
    }
    let wrapper = row().key("mobile/under").h_full().min_h(0.0);
    if !w.compact() {
        return wrapper.child(home);
    }
    let shown = w.mobile.pane == Pane::Home || w.mobile.swipe.moving();
    if covered || !shown {
        return el().key("mobile/under");
    }
    let mut page = wrapper.w(w.mobile.layout().width).child(home);
    if w.mobile.pane == Pane::Home {
        page = page
            .claims_drag_axis(true)
            .on_drag(|w: &mut Window, drag: &mut Drag, tx: &mut Tx| w.swipe_drag(drag, tx));
    }
    page
}

/// `conversation` as the page over Home, sliding with a swipe. As it is off
/// a touch screen, and nothing where a panel has the page.
pub fn over(w: &Window, conversation: El, covered: bool) -> El {
    if !w.touch() {
        return conversation;
    }
    let moving = w.mobile.swipe.moving();
    if w.compact() && (covered || (w.mobile.pane == Pane::Home && !moving)) {
        return el().key("mobile/over");
    }
    let wrapper = col().key("mobile/over").h_full().min_h(0.0);
    if !w.compact() {
        return wrapper.grow(1.0).min_w(0.0).child(conversation);
    }
    let x = if w.motion_reduced() {
        (&w.mobile.swipe.x).into()
    } else {
        w.mobile.swipe.x.smooth(Spring::from_response(0.3, 1.0))
    };
    let mut page = wrapper.fill(w.look.chat).live_offset(x).child(conversation);
    // Over Home while both show, so that Home stays where it is.
    page = if moving {
        page.absolute(0.0, 0.0).w(w.mobile.layout().width)
    } else {
        page.grow(1.0).min_w(0.0)
    };
    if w.mobile.pane == Pane::Conversation && !w.mobile.more_open {
        page = page
            .claims_drag_axis(true)
            .on_drag(|w: &mut Window, drag: &mut Drag, tx: &mut Tx| w.swipe_drag(drag, tx));
    }
    page
}
