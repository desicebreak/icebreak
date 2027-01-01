//! Where and when a forwarded message was sent, under it.

use std::sync::Arc;

use icebreak_model::chat::{ChatMessage, ForwardOrigin};
use icebreak_text::i18n::tr;
use rune::Runtime;

use super::preview;
use crate::window::Window;

fn last(runtime: &mut Runtime<Window>) -> &mut ChatMessage {
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    Arc::make_mut(messages.last_mut().expect("preview has messages"))
}

fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..6 {
        runtime.frame(1.0 / 60.0);
    }
}

fn shows(runtime: &Runtime<Window>, words: &str) -> bool {
    runtime
        .elements()
        .iter()
        .any(|e| e.text.as_deref().is_some_and(|text| text.contains(words)) && !e.exiting)
}

#[test]
fn a_forward_says_where_and_when_it_was_sent() {
    let mut runtime = preview();
    let state = runtime.state.client.state();
    let open = state.selected.clone().expect("a room is open");
    let server = state
        .servers
        .iter()
        .find(|server| server.channels.contains(&open))
        .expect("in a server");
    let elsewhere = server
        .channels
        .iter()
        .filter(|id| **id != open)
        .find_map(|id| {
            let room = state.rooms.iter().find(|room| room.id == *id)?;
            (!room.voice && room.parent.is_none() && !room.locked).then(|| room.clone())
        })
        .expect("another channel");
    let direct = state
        .rooms
        .iter()
        .find(|room| room.direct)
        .cloned()
        .expect("a DM");
    // 2001-09-09, whose date alone is said.
    let timestamp = 1_000_000_000;
    let day = icebreak_text::clock::forwarded(timestamp, 2_000_000_000, false);
    let mut forward = |room: &str| {
        let message = last(&mut runtime);
        message.forwarded = true;
        message.forward_origin = Some(ForwardOrigin {
            room: room.into(),
            item: "d:1".into(),
            timestamp,
        });
        let item = message.item.clone();
        settle(&mut runtime);
        let line = format!("forward/{item}");
        let info = runtime.elements();
        let info = info
            .iter()
            .find(|e| e.key.as_deref() == Some(line.as_str()))
            .expect("the line under the forward");
        (info.label.clone().unwrap_or_default(), info.role)
    };

    let (channel, role) = forward(&elsewhere.id);
    assert!(
        channel.starts_with(&format!("#{}", elsewhere.name)),
        "{channel}"
    );
    assert!(channel.ends_with(&day), "{channel}");
    assert_eq!(role, "button");
    let (person, _) = forward(&direct.id);
    assert!(person.starts_with(&direct.name), "{person}");
    // Somewhere this account can't see: when, and nothing to press.
    let (unseen, role) = forward("d:9:9");
    assert_eq!(unseen, day);
    assert_ne!(role, "button");
    assert!(shows(&runtime, tr("Forwarded")));
}
