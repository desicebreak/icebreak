//! Which of the conversations the sidebar shows load ahead.

use super::*;
use icebreak_model::chat::{ChatRoom, PlaceUses};

const ANNIE: &str = "discord:@me:30";
const HIKERS: &str = "discord:@me:31";

/// The rooms the backend is asked to load, of those the sidebar shows.
fn asked(app: &mut Application, shown: Vec<Arc<ChatRoom>>) -> Vec<String> {
    app.dispatch(Action::RoomsInView(shown))
        .into_iter()
        .find_map(|effect| match effect {
            Effect::Backend(Command::Room(RoomCommand::PrefetchInView { rooms })) => {
                Some(rooms.into_iter().map(|(room, _)| room).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// Channels of a server made after one of `app`'s conversations, by id.
fn channels(app: &Application, count: u64) -> Vec<ChatRoom> {
    let like = app.state.rooms.iter().find(|room| room.id == HIKERS);
    (0..count)
        .map(|n| ChatRoom {
            id: format!("discord:10:{n}"),
            direct: false,
            unread: 0,
            mentions: 0,
            muted: false,
            ..ChatRoom::clone(like.unwrap())
        })
        .collect()
}

fn shown(rooms: Vec<ChatRoom>) -> Vec<Arc<ChatRoom>> {
    rooms.into_iter().map(Arc::new).collect()
}

#[test]
fn mentions_come_first_then_unread_then_what_is_used_most() {
    let mut app = direct_messages::discord_dms(vec![]);
    let now = icebreak_text::clock::now_ms();
    let used = |total: u32| PlaceUses {
        total,
        recent: vec![now],
    };
    app.state.places_used.uses.insert("1".into(), used(2));
    app.state.places_used.uses.insert("2".into(), used(9));
    let mut rooms = channels(&app, 7);
    rooms[3].unread = 1;
    rooms[4].mentions = 1;
    rooms[5].unread = 1;
    rooms[5].muted = true;
    rooms[6].forum = true;
    rooms[6].unread = 1;
    let asked = asked(&mut app, shown(rooms));
    let order = [
        "discord:10:4",
        "discord:10:3",
        "discord:10:2",
        "discord:10:1",
    ];
    assert_eq!(asked, order, "nor one unused, muted or without messages");
}

#[test]
fn dms_load_in_the_order_listed_but_for_the_one_open() {
    let mut app = direct_messages::discord_dms(vec![]);
    app.dispatch(Action::Open(ANNIE.into()));
    app.state.places_used = Default::default();
    let dms: Vec<_> = [ANNIE, HIKERS]
        .iter()
        .filter_map(|id| app.state.rooms.iter().find(|room| room.id == *id).cloned())
        .collect();
    assert_eq!(asked(&mut app, dms), [HIKERS]);
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE), "nothing moves");
}
