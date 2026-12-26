//! The image viewer, and the full images asked for ahead of it.

use super::*;
use icebreak_model::chat::{Attachment, Pixels, Placement};

#[test]
fn the_viewer_steps_through_a_messages_images() {
    let mut app = connected();
    let file = |name: &str, image: bool| Attachment {
        name: name.into(),
        size: None,
        image,
        dimensions: None,
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        gif: None,
        spoiler: false,
        video: false,
        audio: false,
        url: None,
        description: None,
    };
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![ChatMessage {
            id: "m".into(),
            item: "e:m".into(),
            attachments: vec![
                file("a.png", true),
                file("notes.txt", false),
                file("b.png", true),
            ],
            ..Default::default()
        }]),
    }));
    let viewed = |effects: Vec<Effect>| -> Vec<usize> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(Command::Media(MediaCommand::ViewImage { index, .. })) => {
                    Some(index)
                }
                _ => None,
            })
            .collect()
    };
    let view = |index| Action::ViewImage {
        item: "e:m".into(),
        index,
    };
    assert!(
        viewed(app.dispatch(view(1))).is_empty(),
        "a file isn't an image"
    );
    assert!(app.state.viewer.is_none());
    let ahead = |index| Action::Prefetch {
        place: Ahead::Image {
            item: "e:m".into(),
            index,
        },
        sure: false,
    };
    assert!(viewed(app.dispatch(ahead(1))).is_empty());
    assert_eq!(viewed(app.dispatch(ahead(0))), [0], "pointed at, it loads");
    assert_eq!(
        viewed(app.dispatch(view(0))),
        [2],
        "the click waits for the same download, and asks for the image beside"
    );
    let image = |picture| {
        Event::Media(MediaEvent::Image {
            request: 2,
            room: "dm".into(),
            item: "e:m".into(),
            index: 0,
            picture,
        })
    };
    let full = Arc::new(icebreak_model::chat::Picture {
        width: 1,
        height: 1,
        rgba: Pixels::new(1, 1, vec![0; 4]),
        animation: None,
    });
    app.apply(image(Ok(full.clone())));
    assert_eq!(
        app.state.viewer.as_ref().unwrap().pictures[&0],
        Some(Ok(full.clone()))
    );
    app.dispatch(Action::CloseImage);
    assert!(viewed(app.dispatch(view(0))).is_empty(), "it's kept");
    assert_eq!(
        app.state.viewer.as_ref().unwrap().pictures[&0],
        Some(Ok(full)),
        "so it opens on the image at once"
    );
    assert!(
        viewed(app.dispatch(Action::StepImage(1))).is_empty(),
        "on its way already"
    );
    assert_eq!(
        app.state.viewer.as_ref().map(|viewer| viewer.index),
        Some(2),
        "the file is skipped"
    );
    assert!(
        viewed(app.dispatch(Action::StepImage(1))).is_empty(),
        "back to the first, which is already loading"
    );
    assert_eq!(
        app.state.viewer.as_ref().map(|viewer| viewer.index),
        Some(0)
    );
    app.dispatch(Action::StepImage(-1));
    assert_eq!(
        app.state.viewer.as_ref().map(|viewer| viewer.index),
        Some(2),
        "and around backwards"
    );
    app.apply(Event::Media(MediaEvent::Image {
        request: 3,
        room: "dm".into(),
        item: "e:m".into(),
        index: 2,
        picture: Err("gone"),
    }));
    assert_eq!(
        app.state.viewer.as_ref().unwrap().pictures[&2],
        Some(Err("gone"))
    );
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    assert!(app.state.viewer.is_none(), "another room closes it");
}
