//! Pulling a message to the side under a finger, to reply to it, and farther
//! to do more (docs/client/rune.md, "Pulling a message").
//!
//! One message at a time moves, by a [`Live`] offset as the pages do
//! (`swipe.rs`): the view runs as the pull starts, as it reaches what letting
//! go does, and once the message is back.

use std::time::Duration;

use rune::{Drag, El, Haptic, ImpactStrength, Live, Phase, Spring, Tx, WakeKey};

use crate::window::Window;

/// How far a message is pulled for letting go to do the first thing, and the
/// second.
const NEAR: f32 = 56.0;
const FAR: f32 = 132.0;
/// Past the last thing it offers, a message gives this share of the way.
const SLACK: f32 = 0.2;
const GLIDE: f64 = 0.3;
const WAKE: WakeKey = WakeKey::new(0x7075_6c6c);

/// What letting go does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    #[default]
    Nothing,
    Near,
    Far,
}

/// What a finger's drag on a message moves, from its first step on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Moves {
    #[default]
    Undecided,
    /// The conversation's page, off Home.
    Page,
    Message,
}

pub struct Pull {
    item: Option<String>,
    x: Live<[f32; 2]>,
    reach: Reach,
    moves: Moves,
    /// Let go: back in its place by then, on Rune's clock.
    due: Option<Option<f64>>,
}

impl Default for Pull {
    fn default() -> Self {
        Self {
            item: None,
            x: Live::new([0.0, 0.0]),
            reach: Reach::Nothing,
            moves: Moves::Undecided,
            due: None,
        }
    }
}

/// Where a message `dx` along is drawn, and what letting go there does, when
/// it offers a second thing (`far`) or not.
fn pulled(dx: f32, far: bool) -> (f32, Reach) {
    let way = (-dx).max(0.0);
    let most = if far { FAR } else { NEAR };
    let shown = way.min(most) + (way - most).max(0.0) * SLACK;
    let reach = match way {
        way if way >= FAR && far => Reach::Far,
        way if way >= NEAR => Reach::Near,
        _ => Reach::Nothing,
    };
    (-shown, reach)
}

impl Window {
    /// How far `item` has been pulled, while it's the one that is.
    pub fn pulled(&self, item: &str) -> Option<Reach> {
        let pull = &self.mobile.pull;
        (pull.item.as_deref() == Some(item)).then_some(pull.reach)
    }

    /// `row` where the finger has it.
    pub fn at_pull(&self, row: El) -> El {
        let x = &self.mobile.pull.x;
        row.live_offset(if self.motion_reduced() {
            x.into()
        } else {
            x.smooth(Spring::from_response(0.25, 1.0))
        })
    }

    /// A finger's sideways drag on the message `item`: to the left it pulls
    /// the message, and to the right the page, as it does beside one. Once let
    /// go, what that does to the message.
    pub fn pull_drag(&mut self, item: &str, far: bool, drag: &mut Drag, tx: &mut Tx) -> Reach {
        if drag.phase == Phase::Down {
            self.mobile.pull.moves = Moves::Undecided;
        }
        if self.mobile.pull.moves == Moves::Undecided && drag.dx != 0.0 {
            self.mobile.pull.moves = if drag.dx < 0.0 {
                Moves::Message
            } else {
                Moves::Page
            };
        }
        if self.mobile.pull.moves != Moves::Message {
            if self.compact() {
                self.swipe_drag(drag, tx);
            }
            return Reach::Nothing;
        }
        let (x, reach) = pulled(drag.dx, far);
        match drag.phase {
            Phase::Down => {}
            Phase::Move => {
                let pull = &mut self.mobile.pull;
                let goes_on = pull.item.as_deref() == Some(item) && pull.due.is_none();
                pull.x.snap([x, 0.0]);
                if goes_on && pull.reach == reach {
                    tx.live_only();
                    return Reach::Nothing;
                }
                let more = reach > pull.reach && goes_on;
                pull.item = Some(item.to_owned());
                pull.due = None;
                pull.reach = reach;
                if more {
                    self.felt_as(
                        Haptic::Impact(if reach == Reach::Far {
                            ImpactStrength::Medium
                        } else {
                            ImpactStrength::Light
                        }),
                        tx,
                    );
                }
            }
            Phase::Up => {
                let pull = &mut self.mobile.pull;
                pull.moves = Moves::Undecided;
                pull.reach = Reach::Nothing;
                pull.due = Some(None);
                pull.x.set([0.0, 0.0]);
                if !drag.cancelled() {
                    return reach;
                }
            }
        }
        Reach::Nothing
    }

    /// Each frame: lets go of a message that's back in its place. True when
    /// the view has something new to show.
    pub fn pull_sync(&mut self, now: f64, tx: &mut Tx) -> bool {
        match self.mobile.pull.due {
            None => false,
            Some(None) => {
                tx.wake_after_key(WAKE, Duration::from_secs_f64(GLIDE));
                self.mobile.pull.due = Some(Some(now + GLIDE));
                false
            }
            Some(Some(due)) if now < due => false,
            Some(Some(_)) => {
                self.mobile.pull = Pull::default();
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_with_the_finger_as_far_as_it_has_something_to_do() {
        assert_eq!(pulled(30.0, true), (0.0, Reach::Nothing));
        assert_eq!(pulled(-40.0, true), (-40.0, Reach::Nothing));
        assert_eq!(pulled(-56.0, false), (-56.0, Reach::Near));
        assert_eq!(pulled(-156.0, false), (-76.0, Reach::Near));
        assert_eq!(pulled(-131.0, true).1, Reach::Near);
        assert_eq!(pulled(-132.0, true), (-132.0, Reach::Far));
    }
}
