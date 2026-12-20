//! The times messages show follow Settings' clock.

use super::preview;
use icebreak_rune_kit::times::WindowTimes;

#[test]
fn a_messages_time_follows_the_twelve_hour_clock_and_seconds() {
    let mut runtime = preview();
    let mut message = (*runtime.state.client.state().messages[0]).clone();
    // A few days back, so the core words it by its date.
    message.timestamp = icebreak_core::clock::now_ms() / 1000 - 5 * 86_400;
    runtime.state.prefs.put("twelve_hour_clock", &false);
    let plain = runtime.state.sent_time(&message);
    assert_eq!(plain.matches(':').count(), 1, "{plain}");
    assert!(
        !plain.contains('M'),
        "a 24-hour clock has no AM or PM: {plain}"
    );

    runtime.state.prefs.put("clock_seconds", &true);
    let seconds = runtime.state.sent_time(&message);
    assert_eq!(seconds.matches(':').count(), 2, "{seconds}");

    runtime.state.prefs.put("clock_seconds", &false);
    runtime.state.prefs.put("twelve_hour_clock", &true);
    let twelve = runtime.state.sent_time(&message);
    assert!(
        twelve.contains("AM")
            || twelve.contains("PM")
            || twelve.contains("am")
            || twelve.contains("pm"),
        "{twelve}"
    );
}
