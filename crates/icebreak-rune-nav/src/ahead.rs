//! Loading where a click will go before it lands: a row, a server or an image
//! the pointer rests on, and at once the one being pressed, whose press opens it
//! only as the button comes up (docs/client/navigation.md).

use icebreak_app_state::{Action, Ahead};
use icebreak_rune_kit::window::Window;
use rune::{El, Tx, WakeKey};
use std::time::Duration;

/// How long the pointer stays on a place before it loads: less than a person
/// takes to press, and more than sweeping past takes.
const AFTER: Duration = Duration::from_millis(60);
const WAKE: WakeKey = WakeKey::new(0x0070_6565_6b02);

/// The pointer came onto `place`, or left it.
pub(crate) fn over(w: &mut Window, place: &Ahead, over: bool, tx: &mut Tx) {
    let ahead = &mut w.areas.server_admin.peek.ahead;
    if over {
        *ahead = Some((place.clone(), tx.clock() + AFTER.as_secs_f64()));
        tx.wake_after_key(WAKE, AFTER);
    } else {
        ahead.take_if(|(at, _)| at == place);
    }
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
        // A touch may be the start of a scroll.
        if pressing && !w.touch() {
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
