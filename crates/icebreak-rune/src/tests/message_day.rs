//! Message times moving on when the day turns: one timer to midnight, armed
//! while a timeline shows.

use super::preview;

#[test]
fn a_timeline_arms_the_day_once_and_a_turned_day_rebuilds() {
    let mut runtime = preview();
    for _ in 0..4 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(
        !runtime.state.client.state().messages.is_empty(),
        "the preview shows a timeline"
    );
    let today = chrono::Local::now().date_naive();
    assert_eq!(runtime.state.areas.messages.day.armed(), Some(today));
    // A day that has gone by: the next sync works the times out again and
    // arms the timer for the day it is now.
    let before = runtime.state.areas.messages.day.armed();
    runtime.state.areas.messages.day.set_armed(today.pred_opt());
    runtime.frame(1.0 / 60.0);
    assert_eq!(runtime.state.areas.messages.day.armed(), before);
}
