//! The dialogs `cards` has no case for: the ones a message's controls, the
//! header and the Inbox lead to, the quick switcher, the image viewer and
//! safe mode's questions. A room's notifications (the Unreads tab's bell)
//! need a backend's settings to show, and share `modal::panel` with the
//! dialogs here.

use std::sync::Arc;

use icebreak_app_state::{Action, AddPeople, InteractionModal, SelectChoice, SelectMenu};
use icebreak_model::chat::{Attachment, Picture, Pixels, Placement};
use rune::Runtime;

use super::{Case, Close, check, conversation, inside, phone, press, rect, room, settle};
use crate::window::Window;

/// Puts an image on the newest message and opens it.
fn view_an_image(runtime: &mut Runtime<Window>) {
    conversation(runtime);
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("the preview has messages"));
    message.attachments = vec![Attachment {
        name: "a-picture-with-a-rather-long-file-name-from-a-camera.png".into(),
        size: Some(1024),
        image: true,
        dimensions: Some((1920, 1080)),
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        spoiler: false,
        video: false,
        audio: false,
        gif: None,
        url: Some(Arc::from("https://example.invalid/a.png")),
        description: None,
    }];
    let item = message.item.clone();
    runtime.state.dispatch(Action::ViewImage { item, index: 0 });
}

#[test]
fn the_image_viewers_buttons_stay_clear_of_the_status_bar() {
    let mut runtime = phone();
    runtime.set_safe_area([47.0, 0.0, 34.0, 0.0]);
    view_an_image(&mut runtime);
    // A second picture and a link: every button the header has.
    let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
    let message = Arc::make_mut(messages.last_mut().expect("the preview has messages"));
    let second = message.attachments[0].clone();
    message.attachments.push(second);
    settle(&mut runtime);
    for key in [
        "viewer/prev",
        "viewer/next",
        "viewer/zoom",
        "viewer/copy-image",
        "viewer/copy-link",
        "viewer/save",
        "viewer/open-link",
        "viewer/jump",
        "viewer/thumb/0",
        "viewer/thumb/1",
        "viewer/close",
    ] {
        let at = rect(&runtime, key).unwrap_or_else(|| panic!("no `{key}`"));
        assert!(inside(at) && at[1] >= 47.0, "`{key}` at {at:?}");
    }
}

#[test]
fn the_image_viewer_draws_the_picture_on_a_phone() {
    // Each test may run in its own process. Install before Pixels::new.
    icebreak_rune_kit::pictures::install();
    let mut runtime = phone();
    view_an_image(&mut runtime);
    // A picture smaller than the screen keeps its own size.
    let small = Picture {
        width: 200,
        height: 100,
        rgba: Pixels::new(200, 100, vec![200; 200 * 100 * 4]),
        animation: None,
    };
    let viewer = runtime.state.client.app.state.viewer.as_mut();
    let pictures = &mut viewer.expect("the viewer is open").pictures;
    pictures.insert(0, Some(Ok(Arc::new(small))));
    settle(&mut runtime);
    let [_, _, width, height] = rect(&runtime, "viewer/picture").expect("the picture shows");
    assert_eq!([width, height], [200.0, 100.0]);
}

#[test]
fn a_messages_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "A bot's choices",
            card: "select/modal",
            open: |runtime| {
                conversation(runtime);
                let room = room(runtime);
                runtime.state.client.app.state.select_menu = Some(SelectMenu {
                    item: "$message".into(),
                    room,
                    custom_id: "role-select".into(),
                    kind: 3,
                    label: "Choose a role for yourself on this server".into(),
                    min: 1,
                    max: 2,
                    choices: vec![SelectChoice {
                        label: "Rustacean".into(),
                        value: "rust".into(),
                        description: "Systems dev".into(),
                        selected: false,
                        emoji: String::new(),
                    }],
                    query: String::new(),
                    modal_field: None,
                    initial: vec![],
                });
            },
            controls: &["select/search", "select/submit"],
            close: Close::Key("select/close"),
        },
        Case {
            name: "A bot's form",
            card: "bot-modal/container",
            open: |runtime| {
                conversation(runtime);
                runtime.state.client.app.state.interaction_modal = Some(InteractionModal {
                    title: "Tell us about yourself before you join in".into(),
                    id: "1".into(),
                    application_id: "2".into(),
                    guild_id: None,
                    channel_id: "3".into(),
                    custom_id: "about".into(),
                    fields: Vec::new(),
                    supported: false,
                    error: None,
                    nonce: None,
                    shape: Default::default(),
                });
            },
            controls: &["bot-modal/cancel"],
            close: Close::Key("bot-modal/close"),
        },
        Case {
            name: "Image viewer",
            card: "viewer",
            open: view_an_image,
            controls: &[],
            close: Close::Key("viewer/close"),
        },
    ]);
}

#[test]
fn the_headers_and_inboxs_dialogs_fit_and_close() {
    check(&[
        Case {
            name: "Add friends to DM",
            card: "people/modal",
            open: |runtime| {
                conversation(runtime);
                let room = room(runtime);
                runtime.state.client.app.state.add_people = Some(AddPeople {
                    room,
                    query: String::new(),
                    chosen: Vec::new(),
                    adding: false,
                    error: None,
                });
            },
            controls: &[],
            close: Close::Key("people/close"),
        },
        Case {
            name: "Quick switcher",
            card: "switcher",
            open: |runtime| {
                runtime.state.client.app.state.switcher = Some(String::new());
                settle(runtime);
            },
            controls: &["switcher/input"],
            close: Close::Key("switcher/close"),
        },
        Case {
            name: "Switch voice channel",
            card: "voice/switch-modal",
            open: |runtime| {
                let room = runtime.state.client.state().rooms[0].id.clone();
                runtime.state.client.app.state.switch_voice = Some(room);
            },
            controls: &["voice/switch-confirm"],
            close: Close::Key("voice/switch-cancel"),
        },
        Case {
            name: "Mark all as read",
            card: "inbox/confirm-all",
            open: |runtime| {
                conversation(runtime);
                runtime.state.inbox_ui.open = true;
                press(runtime, "mobile/back");
                runtime.state.areas.chrome.confirm_all = true;
            },
            controls: &["inbox/confirm-all/confirm"],
            close: Close::Key("inbox/confirm-all/cancel"),
        },
    ]);
}

#[cfg(feature = "plugins")]
#[test]
fn safe_modes_questions_fit_and_close() {
    use icebreak_app_state::state::plugins::{PowerfulAsk, SignInAsk};
    use icebreak_plugin_api::{PluginId, capability::Capability};
    use icebreak_plugins_store::safe_mode::{Crash, Why};

    check(&[
        Case {
            name: "Didn't close properly",
            card: "plugin-crash",
            open: |runtime| {
                runtime.state.client.app.state.plugin_crash = Some(Crash {
                    plugin: Some("com.example.noisy".into()),
                    name: "A Plugin With A Rather Long Name".into(),
                    why: Some(Why::Hung),
                    seconds: 5,
                    on: 2,
                    paused: vec!["com.example.noisy".into()],
                    at: 0,
                });
            },
            controls: &["plugin-crash/turn-off", "plugin-crash/all-off"],
            close: Close::Key("plugin-crash/keep"),
        },
        Case {
            name: "A powerful permission",
            card: "plugin-powerful",
            open: |runtime| {
                runtime.state.client.app.state.plugin_powerful = Some(PowerfulAsk {
                    plugin: PluginId::parse("com.example.net").expect("valid id"),
                    name: "Net Helper".into(),
                    capability: Capability::MessagesSendAgent,
                    sentence: "Send messages as you, without you typing or confirming them.".into(),
                });
            },
            controls: &["plugin-powerful/allow"],
            close: Close::Key("plugin-powerful/deny"),
        },
        Case {
            name: "A plugin's sign-in",
            card: "plugin-sign-in",
            open: |runtime| {
                runtime.state.client.app.state.plugin_sign_in = Some(SignInAsk {
                    plugin: PluginId::parse("com.example.net").expect("valid id"),
                    name: "Net Helper".into(),
                    provider: "A service with a long name".into(),
                });
            },
            controls: &["plugin-sign-in/input", "plugin-sign-in/submit"],
            close: Close::Key("plugin-sign-in/cancel"),
        },
        Case {
            name: "A plugin's review",
            card: "plugin-review",
            open: |runtime| {
                use icebreak_plugins_ui::page::{Find, Review, View};
                runtime
                    .state
                    .open_settings_on(icebreak_rune_settings::settings::Section::Plugins);
                let _ = runtime.state.client.take_plugin_page_dirty();
                runtime.state.plugins_ui.page = Some(View {
                    find: Find::Review(Box::new(Review {
                        name: "A Plugin With A Rather Long Name".into(),
                        version: "10.20.30".into(),
                        description: "What it is, in a sentence or two. ".repeat(6),
                        source: format!("https://example.org/{}", "long".repeat(30)),
                        commit: "051b765b".into(),
                        capabilities: vec!["messages.read".into(), "messages.send".into()],
                        network: vec!["a-rather-long-host-name.api.example.com".into()],
                        powerful: vec!["Run a program on this computer.".into()],
                        ..Review::default()
                    })),
                    ..View::default()
                });
            },
            controls: &["plugin-review/understood", "plugin-review/install"],
            close: Close::Key("plugin-review/cancel"),
        },
    ]);
}
