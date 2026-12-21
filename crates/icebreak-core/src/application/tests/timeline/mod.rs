//! The timeline: its members and typing line, history, jumps, and what is done to a message.

use super::*;
use icebreak_protocol::chat::{Direction, History};

/// Who types in `room`, as the backend says it after each change.
fn typing_in(app: &mut Application, room: &str, names: &[&str]) {
    app.apply(Event::Room(RoomEvent::Typing {
        room: room.into(),
        names: names.iter().map(|name| (*name).to_owned()).collect(),
    }));
}

fn typing_dms(app: &Application) -> Vec<&str> {
    app.state.typing_dms.iter().map(String::as_str).collect()
}

/// A page of earlier history arrived, with more before it.
fn more(room: &str) -> Event {
    Event::Room(RoomEvent::HistoryLoaded {
        room: room.into(),
        direction: Direction::Earlier,
        history: History::Loaded {
            start: false,
            present: true,
        },
    })
}

mod jumping;
mod typing;
