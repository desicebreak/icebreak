//! Headless tests for image viewer, polls, message forwarding, pins panel,
//! search panel, and jump-to-present.
use icebreak_model::capability::Capability;

use std::sync::Arc;

use icebreak_app_state::{Action, Pins, Search};
use icebreak_model::chat::{Attachment, Placement, Poll, PollAnswer, SearchHit, SearchSort};
use icebreak_protocol::chat::{Event, MediaEvent};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn escape(runtime: &mut rune::Runtime<crate::window::Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

fn image_attachment(name: &str, url: &str) -> Attachment {
    Attachment {
        name: name.into(),
        size: Some(1024),
        image: true,
        dimensions: Some((640, 480)),
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(Arc::from(url)),
        description: None,
    }
}

#[test]
fn image_viewer_opens_steps_and_closes_on_escape() {
    let mut runtime = preview();
    let item = {
        let state = &mut runtime.state.client.app.state;
        let messages = Arc::make_mut(&mut state.messages);
        let msg = Arc::make_mut(messages.last_mut().expect("preview has messages"));
        msg.attachments = vec![
            image_attachment("first.png", "https://example.invalid/first.png"),
            image_attachment("second.png", "https://example.invalid/second.png"),
        ];
        msg.item.clone()
    };
    runtime.state.dispatch(Action::ViewImage { item, index: 0 });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("viewer").is_some(), "viewer overlay opens");
    assert_eq!(
        runtime.state.client.state().viewer.as_ref().unwrap().index,
        0
    );

    press(&mut runtime, "viewer/next");
    assert_eq!(
        runtime.state.client.state().viewer.as_ref().unwrap().index,
        1
    );

    runtime.key(KeyEvent {
        key: Key::Left,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().viewer.as_ref().unwrap().index,
        0
    );

    escape(&mut runtime);
    assert!(runtime.state.client.state().viewer.is_none());
    assert!(runtime.find("viewer").is_none());
}

#[test]
fn an_image_loads_as_the_pointer_rests_on_it_and_never_opens_on_its_preview() {
    use icebreak_model::chat::{Picture, Pixels};
    icebreak_rune_kit::pictures::install();
    let mut runtime = preview();
    let picture = |side: u32| {
        Arc::new(Picture {
            width: side,
            height: side,
            rgba: Pixels::new(side, side, vec![200; (side * side * 4) as usize]),
            animation: None,
        })
    };
    let mut file = image_attachment("a.png", "https://example.invalid/a.png");
    file.dimensions = Some((400, 400));
    file.preview = Some(picture(100));
    let item = {
        let state = &mut runtime.state.client.app.state;
        state.preview = false;
        state.primary_mut().signed_in = Some("1".into());
        state.busy = false;
        state.room_ready = true;
        let messages = Arc::make_mut(&mut state.messages);
        let message = Arc::make_mut(messages.last_mut().expect("preview has messages"));
        message.attachments = vec![file];
        message.item.clone()
    };
    let room = runtime.state.client.state().selected.clone().unwrap();
    let cell = format!("image/{item}/0");
    runtime.invalidate();
    let frames = |runtime: &mut Runtime<Window>, count: usize| {
        for _ in 0..count {
            runtime.frame(1.0 / 60.0);
        }
    };
    frames(&mut runtime, 10);
    let asked = |runtime: &Runtime<Window>| {
        let app = &runtime.state.client.app;
        app.images_ahead
            .find(&item, 0, Some("https://example.invalid/a.png"))
    };
    let (x, y) = runtime.find(&cell).expect("the picture's cell");
    runtime.pointer_move(x, y);
    frames(&mut runtime, 1);
    assert!(
        asked(&runtime).is_none(),
        "it waits for the pointer to rest"
    );
    frames(&mut runtime, 6);
    assert_eq!(asked(&runtime), Some(None), "it's on its way");
    let request = runtime.state.client.app.viewer_request;

    press(&mut runtime, &cell);
    frames(&mut runtime, 2);
    assert!(
        runtime.find("viewer").is_some(),
        "the click opens it at once"
    );
    assert!(
        runtime.find("viewer/picture").is_none(),
        "not on the preview"
    );
    runtime
        .state
        .client
        .app
        .apply(Event::Media(MediaEvent::Image {
            request,
            room,
            item: item.clone(),
            index: 0,
            picture: Ok(picture(300)),
        }));
    runtime.invalidate();
    frames(&mut runtime, 3);
    assert!(runtime.find("viewer/picture").is_some(), "the full image");
}

#[test]
fn poll_votes_and_end_poll_requires_confirmation() {
    let mut runtime = preview();
    let item = {
        let state = &mut runtime.state.client.app.state;
        let messages = Arc::make_mut(&mut state.messages);
        let msg = Arc::make_mut(messages.last_mut().expect("preview has messages"));
        msg.poll = Some(Poll {
            question: "Best toolkit?".into(),
            answers: vec![
                PollAnswer {
                    id: 1,
                    text: "Rune".into(),
                    emoji: None,
                    votes: 3,
                    mine: false,
                },
                PollAnswer {
                    id: 2,
                    text: "Other".into(),
                    emoji: None,
                    votes: 1,
                    mine: false,
                },
            ],
            expiry: None,
            finalized: false,
            multiselect: false,
            can_end: true,
        });
        msg.item.clone()
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find(&format!("poll/{item}")).is_some());
    assert!(
        runtime.find(&format!("poll/end/{item}")).is_some(),
        "poll author sees End Poll button"
    );

    press(&mut runtime, &format!("poll/end/{item}"));
    assert_eq!(
        runtime.state.client.state().confirm_end_poll.as_deref(),
        Some(item.as_str())
    );
    assert!(runtime.find("poll/end-confirm").is_some());

    press(&mut runtime, "poll/end-cancel");
    assert!(runtime.state.client.state().confirm_end_poll.is_none());

    press(&mut runtime, &format!("poll-answer/{item}/1"));
}

#[test]
fn forward_modal_filters_selects_and_closes_on_escape() {
    let mut runtime = preview();
    let item = runtime
        .state
        .client
        .state()
        .messages
        .last()
        .expect("preview message")
        .item
        .clone();
    runtime.state.dispatch(Action::StartForward(item));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("forward").is_some(), "forward modal opens");
    let first = runtime
        .state
        .client
        .state()
        .forward_places()
        .first()
        .map(|room| room.id.clone())
        .expect("at least one forward target");
    press(&mut runtime, &format!("forward/place/{first}"));
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .forwarding
            .as_ref()
            .unwrap()
            .chosen,
        vec![first]
    );

    // A place found and chosen ends the search, in the box as in the list.
    runtime.state.forward_search = rune::TextEdit::new("e");
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let forwarding = |runtime: &rune::Runtime<Window>| {
        let state = runtime.state.client.state();
        state.forwarding.clone().expect("still open")
    };
    assert_eq!(forwarding(&runtime).query, "e");
    let state = runtime.state.client.state();
    let mut found = state
        .forward_places()
        .into_iter()
        .map(|room| room.id.clone());
    let chosen = forwarding(&runtime).chosen;
    let next = found.find(|id| !chosen.contains(id));
    press(
        &mut runtime,
        &format!("forward/place/{}", next.expect("another place")),
    );
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert_eq!(forwarding(&runtime).query, "");
    assert_eq!(runtime.state.forward_search.text, "");

    escape(&mut runtime);
    assert!(runtime.state.client.state().forwarding.is_none());
    assert!(runtime.find("forward").is_none());
}

#[test]
fn pins_panel_opens_shows_items_and_closes() {
    let mut runtime = preview();
    let (room_id, sample) = {
        let state = &mut runtime.state.client.app.state;
        let room_id = state.selected.clone().expect("open room");
        if let Some(room) = state.rooms.iter_mut().find(|r| r.id == room_id) {
            Arc::make_mut(room).capabilities.insert(Capability::Pins);
        }
        let sample = (**state.messages.last().expect("preview message")).clone();
        (room_id, sample)
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    let before = runtime.find("composer/input-row").unwrap();
    let members = runtime.find("members").unwrap();
    press(&mut runtime, "pins/toggle");
    super::settled(&mut runtime, "pins");
    assert_eq!(runtime.find("composer/input-row"), Some(before));
    assert_eq!(runtime.find("members"), Some(members));
    let rect = |key: &str| {
        runtime
            .elements()
            .iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
            .rect
    };
    let [x, y, width, height] = rect("pins");
    let [tx, ty, tw, th] = rect("pins/toggle");
    assert_eq!([width, height], [420.0, 386.0]);
    assert_eq!(x + width, tx + tw);
    assert_eq!(y, ty + th + 8.0);
    assert!(runtime.state.client.state().pins.is_some());
    assert!(runtime.find("pins").is_some());

    runtime.state.client.app.state.pins = Some(Pins {
        room: room_id,
        messages: Some(Ok(vec![sample.clone()])),
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find(&format!("pin/{}", sample.item)).is_some());

    // A click in unused space inside the card is not an outside click.
    runtime.pointer_down(x + 24.0, y + height - 20.0);
    runtime.pointer_up(x + 24.0, y + height - 20.0);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.client.state().pins.is_some());
    press(&mut runtime, "pins/toggle");
    assert!(runtime.state.client.state().pins.is_none());
    assert!(runtime.find("pins").is_none());
    press(&mut runtime, "pins/toggle");
    super::settled(&mut runtime, "pins");
    runtime.pointer_down(100.0, 170.0);
    runtime.pointer_up(100.0, 170.0);
    runtime.frame(1.0 / 60.0);
    assert!(runtime.state.client.state().pins.is_none());
}

#[test]
fn search_panel_displays_results_and_sorts_and_closes() {
    let mut runtime = preview();
    let (place, room_id, sample) = {
        let state = &mut runtime.state.client.app.state;
        let room_id = state.selected.clone().expect("open room");
        if let Some(room) = state.rooms.iter_mut().find(|r| r.id == room_id) {
            Arc::make_mut(room).capabilities.insert(Capability::Search);
        }
        let place = state.search_place().expect("search place");
        let sample = (**state.messages.last().expect("preview message")).clone();
        (place, room_id, sample)
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    let input = runtime.find("search/input").unwrap();

    runtime.state.client.app.state.search = Some(Search {
        place,
        query: "hello".into(),
        sort: SearchSort::Newest,
        words: "hello".into(),
        total: 1,
        page: 0,
        results: vec![SearchHit {
            room: room_id,
            message: sample.clone(),
            thread: None,
        }],
        loading: false,
        indexing: false,
        indexing_older: false,
        show_hidden: false,
        error: None,
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("search").is_some());
    assert_eq!(runtime.find("search/input"), Some(input));
    assert!(runtime.find("members").is_none());
    let panel = runtime
        .elements()
        .iter()
        .find(|e| e.key.as_deref() == Some("search"))
        .unwrap()
        .rect;
    assert_eq!(panel[2], 420.0);
    assert_eq!(panel[0] + panel[2], crate::SIZE.0);
    assert!(
        runtime
            .find(&format!("search-hit/{}", sample.item))
            .is_some()
    );

    press(&mut runtime, "search/sort-old");
    assert_eq!(
        runtime.state.client.state().search.as_ref().unwrap().sort,
        SearchSort::Oldest
    );

    escape(&mut runtime);
    assert!(runtime.state.client.state().search.is_none());
    assert!(runtime.find("search").is_none());
}

#[test]
fn detached_timeline_shows_jump_to_present_bar() {
    let mut runtime = preview();
    assert!(runtime.find("timeline/detached").is_none());

    runtime.state.client.app.state.detached = true;
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    assert!(runtime.find("timeline/detached").is_some());
    press(&mut runtime, "timeline/jump-present");
    assert!(!runtime.state.client.state().detached);
    assert!(runtime.find("timeline/detached").is_none());
}
