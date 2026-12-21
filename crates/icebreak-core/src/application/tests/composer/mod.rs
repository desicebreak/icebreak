//! The composer: drafts, replies, edits and files.

use super::*;

/// A room with a message of Bob's and one of this account's. An open edit is
/// its own field, as in Discord's inline editor, so the composer keeps its
/// draft and its reply.
fn editing_app() -> Application {
    let mut app = connected();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("e:$bob", false), message("e:$mine", true)]),
    }));
    app
}

fn edit_command(effects: Vec<Effect>) -> (String, String) {
    match effects.as_slice() {
        [Effect::Backend(Command::Room(RoomCommand::Edit { item, body, .. }))] => {
            (item.clone(), body.clone())
        }
        other => panic!("expected one edit command, got {} effects", other.len()),
    }
}

mod edits;
mod uploads;
