//! The emoji, GIF and sticker pickers.

use super::*;

mod favourite_picks;
mod gif_picker;
mod missing_gifs;
mod prefetching;

/// A connected account with a server's channel open.
fn in_a_channel() -> Application {
    use icebreak_discord_proto::ready::{Channel, Server};
    let mut app = connected();
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Online,
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Test".into(),
            text_channels: vec![Channel {
                id: "21".into(),
                name: "general".into(),
                ..Default::default()
            }],
            ..Default::default()
        })],
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![]),
    }));
    app
}
