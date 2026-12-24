//! Where the timeline goes and what counts as read: the newest message in
//! view with the window in front, a jump to a message, the "New" divider and
//! the bar back to it.

use std::sync::Arc;

use icebreak_app_state::Action;
use rune::Runtime;

use super::{preview, settled};
use crate::{desktop::WindowDesktop, window::Window};

/// The preview's room with `count` messages, in a window in front.
fn long(count: usize) -> Runtime<Window> {
    let mut runtime = preview();
    let messages = &mut runtime.state.client.app.state.messages;
    let first = messages[0].clone();
    *messages = Arc::new(
        (0..count)
            .map(|n| {
                let mut message = (*first).clone();
                message.item = format!("m{n}");
                message.body = format!("message {n}");
                Arc::new(message)
            })
            .collect(),
    );
    runtime.update(|w, tx| w.on_focus(true, tx));
    run(&mut runtime);
    runtime
}

fn run(runtime: &mut Runtime<Window>) {
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
    }
}

fn reading(runtime: &Runtime<Window>) -> bool {
    runtime.state.client.state().reading
}

#[test]
fn the_newest_in_view_is_read_only_with_the_window_in_front() {
    let mut runtime = long(80);
    assert!(reading(&runtime), "it opens at the newest");
    runtime.update(|w, tx| w.on_focus(false, tx));
    assert!(!reading(&runtime), "behind another window");
    runtime.update(|w, tx| w.on_focus(true, tx));
    assert!(reading(&runtime));

    runtime.update(|_, tx| tx.scroll_to_instant("timeline", 0.0, 0.0));
    run(&mut runtime);
    assert!(!reading(&runtime), "scrolled up");
    runtime.update(|_, tx| tx.scroll_to_bottom_instant("timeline"));
    run(&mut runtime);
    assert!(reading(&runtime));

    runtime.state.settings.open = true;
    run(&mut runtime);
    assert!(!reading(&runtime), "Settings covers it");
}

#[test]
fn a_jump_shows_its_message_and_tints_it_a_moment() {
    let mut runtime = long(200);
    assert!(runtime.find("m20").is_none());
    runtime.state.dispatch(Action::Jump("m20".into()));
    run(&mut runtime);
    let (_, y) = settled(&mut runtime, "m20");
    assert!((0.0..crate::SIZE.1).contains(&y), "{y}");
    assert!(!reading(&runtime), "the newest is out of view");
    let tint = |runtime: &Runtime<Window>| runtime.state.areas.messages.place.tint.is_some();
    assert!(tint(&runtime));
    for _ in 0..150 {
        runtime.frame(1.0 / 60.0);
    }
    assert!(!tint(&runtime));

    // Back to it once more, as each click asks.
    runtime.update(|_, tx| tx.scroll_to_bottom_instant("timeline"));
    run(&mut runtime);
    runtime.state.dispatch(Action::Jump("m20".into()));
    run(&mut runtime);
    settled(&mut runtime, "m20");
}

#[test]
fn unread_messages_open_at_the_divider_under_their_bar() {
    let mut runtime = long(200);
    let state = &mut runtime.state.client.app.state;
    // As the core places the divider.
    state.caught_up = false;
    state.first_unread = Some("m100".into());
    state.unread_jump += 1;
    state.reading = false;
    run(&mut runtime);
    let (_, y) = settled(&mut runtime, "m100");
    let (_, bar) = settled(&mut runtime, "timeline/unread");
    assert!(
        bar < y && y < bar + 150.0,
        "the bar at {bar}, the first unread at {y}"
    );
    assert!(!reading(&runtime), "the newest wasn't seen");

    // The bar stays over the messages, and jumps back.
    runtime.update(|_, tx| tx.scroll_to_instant("timeline", 0.0, 0.0));
    run(&mut runtime);
    assert!(runtime.find("m100").is_none());
    super::press(&mut runtime, "timeline/unread/jump");
    run(&mut runtime);
    settled(&mut runtime, "m100");

    runtime.update(|_, tx| tx.scroll_to_bottom_instant("timeline"));
    run(&mut runtime);
    assert!(reading(&runtime));
    assert!(runtime.find("timeline/unread").is_none(), "all read");
}

#[test]
fn sending_a_message_brings_the_view_to_the_end() {
    let mut runtime = long(80);
    runtime.update(|_, tx| tx.scroll_to_instant("timeline", 0.0, 0.0));
    run(&mut runtime);
    assert!(!reading(&runtime));
    runtime.state.dispatch(Action::SetDraft("hello".into()));
    runtime.state.dispatch(Action::Send);
    run(&mut runtime);
    assert!(reading(&runtime));
    let sent = runtime.state.client.state().messages.last().unwrap();
    assert_eq!(sent.body, "hello");
    let item = sent.item.clone();
    settled(&mut runtime, &item);
}

#[test]
fn new_messages_that_all_fit_show_their_divider_and_never_the_bar() {
    let mut runtime = long(6);
    let state = &mut runtime.state.client.app.state;
    state.caught_up = false;
    state.first_unread = Some("m4".into());
    state.unread_jump += 1;
    state.reading = false;
    runtime.frame(1.0 / 60.0);
    let mut divider = None;
    for _ in 0..30 {
        runtime.frame(1.0 / 60.0);
        assert!(runtime.find("timeline/unread").is_none(), "the bar flashed");
        let at = runtime
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some("timeline/new"))
            .expect("the divider stays")
            .rect;
        assert_eq!(*divider.get_or_insert(at), at, "the divider moved");
    }
    assert!(runtime.state.client.state().caught_up, "all read");
}
