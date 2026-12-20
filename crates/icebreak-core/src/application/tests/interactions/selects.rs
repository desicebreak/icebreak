use super::*;
use icebreak_model::chat::{Card, CardRow};

#[cfg(feature = "discord")]
#[test]
fn message_and_modal_channel_selects_only_offer_allowed_types() {
    use icebreak_discord_api::service::Snapshot;
    use icebreak_discord_proto::ready::{Category, Channel, Server};
    let snapshot = Arc::new(Snapshot {
        user_id: Some("me".into()),
        servers: vec![
            Arc::new(Server {
                id: "10".into(),
                owner_id: Some("me".into()),
                categories: Arc::new(HashMap::from([(
                    "4".into(),
                    Category {
                        name: "Projects".into(),
                        ..Default::default()
                    },
                )])),
                text_channels: [0, 5, 15, 16]
                    .into_iter()
                    .map(|kind| Channel {
                        id: kind.to_string(),
                        channel_type: Some(kind),
                        ..Default::default()
                    })
                    .collect(),
                voice_channels: [2, 13]
                    .into_iter()
                    .map(|kind| Channel {
                        id: kind.to_string(),
                        channel_type: Some(kind),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .into(),
        ],
        ..Default::default()
    });
    let mut app = Application::default();
    app.state
        .keep_view(Arc::new(icebreak_protocol::chat::AccountView {
            directory: snapshot,
            ..icebreak_protocol::chat::AccountView::new(Network::Discord)
        }));
    app.state.rooms = [0, 2, 5, 13, 15, 16]
        .into_iter()
        .map(|kind| {
            Arc::new(preview_room(
                &format!("discord:10:{kind}"),
                &kind.to_string(),
                false,
                0,
            ))
        })
        .collect();
    app.state.selected = Some("discord:10:0".into());
    app.state.messages = Arc::new(vec![Arc::new(ChatMessage {
        item: "d:1".into(),
        cards: vec![Card {
            rows: vec![CardRow::Select {
                text: "Text channel".into(),
                disabled: false,
                kind: 8,
                custom_id: "channel".into(),
                options: vec![],
                defaults: vec![],
                channel_types: vec![0],
                min_values: 1,
                max_values: 1,
            }],
            ..Default::default()
        }],
        ..Default::default()
    })]);
    app.dispatch(Action::Overlay(OverlayAction::OpenSelect {
        item: "d:1".into(),
        custom_id: "channel".into(),
    }));
    let menu = app.state.select_menu.as_ref().unwrap();
    assert_eq!(
        menu.choices
            .iter()
            .map(|choice| choice.value.as_str())
            .collect::<Vec<_>>(),
        ["0"]
    );
    app.dispatch(Action::Overlay(OverlayAction::CloseSelect));
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 8, "custom_id": "channel", "channel_types": [2, 13]
    })));
    app.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(0)));
    let menu = app.state.select_menu.as_ref().unwrap();
    assert_eq!(
        menu.choices
            .iter()
            .map(|choice| choice.value.as_str())
            .collect::<Vec<_>>(),
        ["2", "13"]
    );
    app.dispatch(Action::Overlay(OverlayAction::CloseSelect));
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 8, "custom_id": "category", "channel_types": [4]
    })));
    app.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(0)));
    let choices = &app.state.select_menu.as_ref().unwrap().choices;
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].value, "4");
    assert_eq!(choices[0].label, "Projects");
    app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(0)));
    app.dispatch(Action::Overlay(OverlayAction::SubmitSelect));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(modal.valid());
    assert_eq!(modal.submitted().0[0]["component"]["values"], json!(["4"]));
    assert!(
        app.entity_choices(8, "discord:10:0", &[])
            .iter()
            .any(|choice| choice.value == "4")
    );
}

#[test]
#[cfg(feature = "discord")]
fn nonce_uses_discord_snowflake_format() {
    let nonce = interaction_nonce().parse::<u64>().unwrap();
    let current = icebreak_discord_proto::message::nonce()
        .parse::<u64>()
        .unwrap();
    assert_eq!(nonce & ((1 << 22) - 1), 0);
    assert!(nonce <= current);
    assert!(current - nonce < (1 << 22) * 1000);
}

#[test]
fn modal_submission_preserves_input_shape_and_values() {
    let mut modal = InteractionModal::parse(json!({
        "id": "42", "channel_id": "7", "custom_id": "edit",
        "application": {"id": "3"}, "title": "Edit setting", "nonce": "click",
        "components": [
            {"type": 1, "components": [{"type": 4, "custom_id": "short", "label": "Name", "style": 1, "required": true}]},
            {"type": 18, "label": "Reason", "component": {"type": 4, "custom_id": "long", "style": 2, "required": false}}
        ]
    })).unwrap();
    assert!(modal.supported);
    assert!(!modal.valid());
    modal.fields[0].value = "Updated".into();
    modal.fields[1].value = "Because".into();
    assert!(modal.valid());
    assert_eq!(
        modal.submitted().0,
        json!([
            {"type": 1, "components": [{"type": 4, "custom_id": "short", "value": "Updated"}]},
            {"type": 18, "component": {"type": 4, "custom_id": "long", "value": "Because"}}
        ])
    );
}

#[test]
fn modal_submission_includes_selected_values() {
    let mut modal = InteractionModal::parse(json!({
        "id": "42", "channel_id": "7", "custom_id": "assign",
        "application": {"id": "3"}, "title": "Assign role",
        "components": [
            {"type": 18, "label": "Role", "component": {
                "type": 6, "custom_id": "role", "min_values": 1, "max_values": 1,
                "default_values": [{"id": "11", "type": "role"}]
            }}
        ]
    }))
    .unwrap();
    assert!(modal.valid());
    assert_eq!(
        modal.submitted().0,
        json!([
            {"type": 18, "component": {"type": 6, "custom_id": "role", "values": ["11"]}}
        ])
    );
    modal.fields[0].values.clear();
    assert!(!modal.valid());
}

#[test]
fn a_single_menu_sends_its_pick_at_once() {
    let mut app = new_application();
    with_menu(&mut app, "env", 1);
    app.dispatch(Action::Overlay(OverlayAction::OpenSelect {
        item: "d:1".into(),
        custom_id: "env".into(),
    }));
    let menu = app.state.select_menu.as_ref().unwrap();
    assert_eq!(menu.choices[1].emoji, ":party:");
    assert_eq!(menu.initial, ["a"]);
    // The option already picked closes it, sending nothing.
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(0)))
            .is_empty()
    );
    assert!(app.state.select_menu.is_none());
    app.dispatch(Action::Overlay(OverlayAction::OpenSelect {
        item: "d:1".into(),
        custom_id: "env".into(),
    }));
    let effects = app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(1)));
    assert_eq!(sent_values(&effects), ["b"]);
    assert!(app.state.select_menu.is_none());
    assert!(app.state.interactions.busy("d:1"));
}

#[test]
fn a_menu_of_several_sends_when_it_closes_if_its_picks_changed() {
    let mut app = new_application();
    with_menu(&mut app, "checks", 3);
    let open = |app: &mut Application| {
        app.dispatch(Action::Overlay(OverlayAction::OpenSelect {
            item: "d:1".into(),
            custom_id: "checks".into(),
        }))
    };
    open(&mut app);
    // Unchanged: nothing goes.
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::CloseSelect))
            .is_empty()
    );
    open(&mut app);
    // Fewer than it takes: nothing goes either.
    app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(0)));
    assert!(app.state.select_menu.is_some());
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::CloseSelect))
            .is_empty()
    );
    assert!(app.state.select_menu.is_none());
    open(&mut app);
    app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(2)));
    let effects = app.dispatch(Action::Overlay(OverlayAction::CloseSelect));
    assert_eq!(sent_values(&effects), ["a", "c"]);
}

#[test]
fn a_forms_single_menu_takes_its_pick_and_closes() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick",
        "options": [{"label": "A", "value": "a"}, {"label": "B", "value": "b", "emoji": {"name": "🅱️"}}]
    })));
    app.dispatch(Action::Overlay(OverlayAction::OpenModalSelect(0)));
    assert_eq!(
        app.state.select_menu.as_ref().unwrap().choices[1].emoji,
        "🅱️"
    );
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::ToggleSelect(1)))
            .is_empty()
    );
    assert!(app.state.select_menu.is_none());
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.fields[0].values, ["b"]);
}

#[test]
fn radio_checkbox_and_file_fields_fill_and_submit_as_discord_takes_them() {
    let mut app = new_application();
    let modal = InteractionModal::parse(json!({
        "id": "42", "channel_id": "7", "guild_id": "10", "custom_id": "survey",
        "application": {"id": "3"}, "title": "Survey",
        "components": [
            {"type": 10, "content": "## Before you start\n**Read** this."},
            {"type": 18, "label": "Size", "description": "Pick one", "component": {
                "type": 21, "custom_id": "size", "options": [
                    {"label": "Small", "value": "s"}, {"label": "Large", "value": "l", "default": true}]}},
            {"type": 18, "label": "Areas", "component": {
                "type": 22, "custom_id": "areas", "max_values": 2, "options": [
                    {"label": "Chat", "value": "chat"}, {"label": "Calls", "value": "calls"},
                    {"label": "Bots", "value": "bots"}]}},
            {"type": 18, "label": "Agree", "component": {"type": 23, "custom_id": "agree"}},
            {"type": 18, "label": "Screenshots", "component": {
                "type": 19, "custom_id": "shots", "max_values": 2, "required": true}},
            {"type": 18, "label": "Logs", "component": {"type": 19, "custom_id": "logs"}},
        ]
    }))
    .unwrap();
    assert!(modal.supported);
    let kinds: Vec<_> = modal.fields.iter().map(|field| field.kind).collect();
    assert_eq!(
        kinds,
        [
            TEXT_DISPLAY,
            RADIO_GROUP,
            CHECKBOX_GROUP,
            CHECKBOX,
            FILE_UPLOAD,
            FILE_UPLOAD
        ]
    );
    assert_eq!(modal.fields[1].description, "Pick one");
    assert_eq!(modal.fields[1].values, ["l"]);
    assert!(!modal.fields[5].required);
    // A required upload and a checkbox group without a pick hold it back.
    assert!(!modal.valid());
    app.state.interaction_modal = Some(modal);
    let set = |app: &mut Application, index: usize, value: &str| {
        app.dispatch(Action::Overlay(OverlayAction::SetModalField {
            index,
            value: value.into(),
        }));
    };
    set(&mut app, 1, "s");
    set(&mut app, 1, "nothing offered");
    for value in ["chat", "calls", "bots", "chat"] {
        set(&mut app, 2, value);
    }
    set(&mut app, 3, "");
    app.dispatch(Action::Overlay(OverlayAction::AddModalFiles {
        index: 4,
        files: vec![
            "/tmp/a.png".into(),
            "/tmp/b.png".into(),
            "/tmp/c.png".into(),
        ],
    }));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Screenshots takes up to 2 files.")
    );
    app.dispatch(Action::Overlay(OverlayAction::RemoveModalFile {
        index: 4,
        file: 0,
    }));
    app.dispatch(Action::Overlay(OverlayAction::AddModalFiles {
        index: 5,
        files: vec!["/tmp/log.txt".into()],
    }));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(modal.valid());
    let (components, files) = modal.submitted();
    assert_eq!(
        components,
        json!([
            {"type": 10},
            {"type": 18, "component": {"type": 21, "custom_id": "size", "value": "s"}},
            {"type": 18, "component": {"type": 22, "custom_id": "areas", "values": ["calls"]}},
            {"type": 18, "component": {"type": 23, "custom_id": "agree", "value": true}},
            {"type": 18, "component": {"type": 19, "custom_id": "shots", "values": [0]}},
            {"type": 18, "component": {"type": 19, "custom_id": "logs", "values": [1]}},
        ])
    );
    assert_eq!(
        files,
        [PathBuf::from("/tmp/b.png"), PathBuf::from("/tmp/log.txt")]
    );
    let effects = app.dispatch(Action::Overlay(OverlayAction::SubmitModal));
    let [Effect::Backend(Command::Apps(AppsCommand::Interact(interaction)))] = effects.as_slice()
    else {
        panic!("the form is sent");
    };
    assert!(matches!(interaction.as_ref(), Interaction::Modal { files, .. } if files.len() == 2));
}
