//! Loading where a click will go before it lands: a row, a server or an image
//! the pointer rests on, and at once the one being pressed, whose press opens it
//! only as the button comes up (docs/client/navigation.md). A finger rests
//! nowhere before it presses, so what it's on loads almost as it lands.

use icebreak_app_state::{Action, Ahead};
use icebreak_rune_kit::window::Window;
use rune::{El, Tx, WakeKey};
use std::time::Duration;

/// How long the pointer stays on a place before it loads: less than a person
/// takes to press, and more than sweeping past takes.
const AFTER: Duration = Duration::from_millis(60);
/// How long a finger does: less than a tap takes, and long enough for a
/// flick to have begun to scroll, which takes the press away.
const TOUCHED: Duration = Duration::from_millis(25);
const WAKE: WakeKey = WakeKey::new(0x0070_6565_6b02);

/// The pointer came onto `place`, or left it.
pub(crate) fn over(w: &mut Window, place: &Ahead, over: bool, tx: &mut Tx) {
    if over {
        wait(w, place, AFTER, tx);
    } else {
        leave(w, place);
    }
}

/// Loads `place` after `delay`, or when it's already due if that's sooner:
/// a finger comes onto a place and presses it at once.
fn wait(w: &mut Window, place: &Ahead, delay: Duration, tx: &mut Tx) {
    let due = tx.clock() + delay.as_secs_f64();
    let ahead = &mut w.areas.server_admin.peek.ahead;
    if ahead
        .as_ref()
        .is_some_and(|(at, sooner)| at == place && *sooner <= due)
    {
        return;
    }
    *ahead = Some((place.clone(), due));
    tx.wake_after_key(WAKE, delay);
}

fn leave(w: &mut Window, place: &Ahead) {
    let ahead = &mut w.areas.server_admin.peek.ahead;
    ahead.take_if(|(at, _)| at == place);
}

/// `item`, a control that opens `place`: it loads once the pointer has rested
/// on it, or as the press begins.
pub fn rested(item: El, place: Ahead) -> El {
    let hovered = place.clone();
    pressed(item, place).on_hover_change(move |w: &mut Window, inside: bool, tx: &mut Tx| {
        tx.live_only();
        over(w, &hovered, inside, tx);
    })
}

/// `item`, a control that opens `place`: it loads as the press begins.
pub(crate) fn pressed(item: El, place: Ahead) -> El {
    item.on_pressing_change(move |w: &mut Window, pressing: bool, tx: &mut Tx| {
        tx.live_only();
        if w.touch() {
            // A touch may be the start of a scroll, which ends the press.
            if pressing {
                wait(w, &place, TOUCHED, tx);
            } else {
                leave(w, &place);
            }
        } else if pressing {
            w.areas.server_admin.peek.ahead = None;
            w.dispatch(Action::Prefetch {
                place: place.clone(),
                sure: true,
            });
        }
    })
}

/// After a wake: loads the place the pointer has rested on.
pub(crate) fn sync(w: &mut Window, tx: &Tx) {
    let ahead = &mut w.areas.server_admin.peek.ahead;
    if let Some((place, _)) = ahead.take_if(|(_, due)| tx.clock() >= *due) {
        w.dispatch(Action::Prefetch { place, sure: false });
    }
}
