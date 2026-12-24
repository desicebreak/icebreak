//! A conversation chosen in the window shows with the pictures on screen,
//! not before them.

use super::*;
use icebreak_model::chat::{Attachment, CustomEmoji, Placement};
use icebreak_protocol::chat::Direction;

const ANNIE: &str = "discord:@me:30";
const HIKERS: &str = "discord:@me:31";
const FACE: &str = "https://cdn.discordapp.com/avatars/5/a.png";
const CAKE: &str = "https://cdn.discordapp.com/emojis/7.png?size=48";

/// The window, 600 high, with Annie's DM on screen and the hikers' chosen.
fn chosen() -> Application {
    let mut app = direct_messages::discord_dms(vec![]);
    app.dispatch(Action::Open(ANNIE.into()));
    app.apply(window(ANNIE, Direction::Latest, true));
    app.waits_to_show = true;
    app.view_height = 600.0;
    app.dispatch(Action::SelectRoom(HIKERS.into()));
    app
}

fn comes(app: &mut Application, messages: Vec<ChatMessage>) -> Vec<Effect> {
    let mut effects = app.apply(Event::Room(RoomEvent::Timeline {
        room: HIKERS.into(),
        messages: timeline(messages),
    }));
    effects.extend(app.apply(window(HIKERS, Direction::Latest, true)));
    effects
}

fn with_face(id: u64) -> ChatMessage {
    ChatMessage {
        avatar: Some(FACE.into()),
        ..message(&format!("d:{id}"), false)
    }
}

fn arrives(url: &str) -> Event {
    Event::Media(MediaEvent::Picture {
        url: url.into(),
        picture: Arc::new(Picture::default()),
    })
}

fn asked(effects: &[Effect]) -> Vec<&str> {
    effects
        .iter()
        .flat_map(|effect| match effect {
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) => urls.as_slice(),
            _ => &[],
        })
        .map(String::as_str)
        .collect()
}

#[test]
fn it_shows_once_its_faces_and_emoji_are_here() {
    let mut app = chosen();
    let mut last = with_face(9);
    last.emoji.push(CustomEmoji {
        id: "7".into(),
        text: ":cake:".into(),
        picture: CAKE.into(),
        animated: false,
        usable: true,
    });
    let effects = comes(&mut app, vec![with_face(8), last]);
    assert_eq!(asked(&effects), [FACE, CAKE], "each once");
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
    app.apply(arrives(FACE));
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
    app.apply(arrives(CAKE));
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
    assert_eq!(app.state.messages.len(), 2);
    // What's here already keeps nobody waiting.
    app.dispatch(Action::SelectRoom(ANNIE.into()));
    app.apply(window(ANNIE, Direction::Latest, true));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: ANNIE.into(),
        messages: timeline(vec![with_face(3)]),
    }));
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
}

#[test]
fn a_picture_that_cant_be_had_holds_nothing_up() {
    let mut app = chosen();
    comes(&mut app, vec![with_face(9)]);
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
    app.apply(Event::Media(MediaEvent::NoPicture(FACE.into())));
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
}

#[test]
fn a_slow_picture_is_waited_for_only_so_long() {
    let mut app = chosen();
    comes(&mut app, vec![with_face(9)]);
    let opening = app.state.opening.as_mut().expect("on its way");
    assert!(opening.patience().is_some_and(|left| !left.is_zero()));
    opening.give_up();
    app.open_ready();
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
}

#[test]
fn a_photo_is_waited_for_and_the_backend_told_of_it() {
    let photo = |preview: Option<Arc<Picture>>| ChatMessage {
        attachments: vec![Attachment {
            name: "photo.png".into(),
            size: None,
            image: true,
            dimensions: Some((800, 600)),
            preview,
            preview_failed: false,
            placement: Placement::Message,
            from_embed: false,
            spoiler: false,
            video: false,
            audio: false,
            gif: None,
            url: None,
            description: None,
        }],
        ..message("d:9", false)
    };
    let mut app = chosen();
    let effects = comes(&mut app, vec![photo(None)]);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::VisibleMessages { room, items, .. }))
            if room == HIKERS && *items == ["d:9"]
    )));
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: HIKERS.into(),
        messages: timeline(vec![photo(Some(Arc::new(Picture::default())))]),
    }));
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
}

#[test]
fn it_waits_for_the_pictures_drawn_beside_it() {
    let mut app = chosen();
    app.draws_beside = Some(|_| vec![FACE.into()]);
    let effects = comes(&mut app, vec![message("d:9", false)]);
    assert_eq!(asked(&effects), [FACE]);
    assert_eq!(app.state.selected.as_deref(), Some(ANNIE));
    app.apply(arrives(FACE));
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
}

#[test]
fn faces_out_of_sight_hold_nothing_up() {
    let mut app = chosen();
    let mut messages = vec![with_face(1)];
    messages.extend((2..=80).map(|id| message(&format!("d:{id}"), false)));
    comes(&mut app, messages);
    assert_eq!(app.state.selected.as_deref(), Some(HIKERS));
}

#[test]
fn a_statuss_emoji_outlives_the_emoji_picker() {
    let mut app = chosen();
    app.dispatch(Action::LoadPictures(vec![CAKE.into()]));
    app.status_emoji_shown(CAKE);
    app.apply(arrives(CAKE));
    app.dispatch(Action::UnloadEmojiPictures);
    assert!(app.state.pictures.contains_key(CAKE));
    app.release_unshown_pictures(vec![]);
    assert!(app.state.pictures.contains_key(CAKE));
}
