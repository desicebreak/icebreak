use super::*;
use crate::chat::Interaction;
use icebreak_app_state::state::interactions::{
    CHECKBOX, CHECKBOX_GROUP, FILE_UPLOAD, InteractionModal, NO_ANSWER, RADIO_GROUP, TEXT_DISPLAY,
    TEXT_INPUT, UNSUPPORTED, interaction_nonce,
};
use serde_json::{Value, json};

/// The one interaction waiting for Discord.
fn only_pending(app: &Application) -> String {
    let pending = &app.state.interactions.pending;
    assert_eq!(pending.len(), 1, "one interaction pending");
    pending[0].0.clone()
}

/// A bot's message in #7 of server 10 with buttons `ids`.
fn with_buttons(app: &mut Application, item: &str, ids: &[&str]) {
    app.state.selected = Some("discord:10:7".into());
    let message = Arc::new(ChatMessage {
        item: item.into(),
        sender: "discord:3".into(),
        bot: true,
        cards: vec![chat::Card {
            rows: vec![chat::CardRow::Buttons(
                ids.iter()
                    .map(|id| chat::CardButton {
                        label: id.to_string(),
                        style: chat::ButtonStyle::Primary,
                        url: None,
                        custom_id: Some(id.to_string()),
                        sku_id: None,
                        disabled: false,
                    })
                    .collect(),
            )],
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut messages = app.state.messages.as_ref().clone();
    messages.push(message);
    app.state.messages = Arc::new(messages);
}

fn modal_with(component: Value) -> InteractionModal {
    InteractionModal::parse(json!({
        "id": "42", "channel_id": "7", "guild_id": "10", "custom_id": "edit",
        "application": {"id": "3"}, "title": "Edit",
        "components": [{"type": 18, "label": "Answer", "component": component}]
    }))
    .unwrap()
}

#[test]
fn optional_single_select_can_clear_a_default_and_submit_empty() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick", "required": false,
        "options": [{"label": "A", "value": "a", "default": true}]
    })));
    app.dispatch(Action::OpenModalSelect(0));
    assert_eq!(app.state.select_menu.as_ref().unwrap().min, 0);
    app.dispatch(Action::ToggleSelect(0));
    app.dispatch(Action::SubmitSelect);
    assert!(app.state.select_menu.is_none());
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(modal.fields[0].values.is_empty());
    assert!(modal.valid());
}

#[test]
fn required_single_select_keeps_its_selection() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick",
        "options": [{"label": "A", "value": "a", "default": true}]
    })));
    app.dispatch(Action::OpenModalSelect(0));
    app.dispatch(Action::ToggleSelect(0));
    // Picking it again closes the menu, the pick unchanged.
    assert!(app.state.select_menu.is_none());
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.fields[0].values, ["a"]);
}

#[test]
fn failed_modal_submission_keeps_values_and_can_be_retried() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 4, "custom_id": "reason", "value": "Keep this answer"
    })));
    let effects = app.dispatch(Action::SubmitModal);
    assert!(matches!(
        effects.first(),
        Some(Effect::Backend(Command::Discord(DiscordCommand::Interact(
            _
        ))))
    ));
    assert!(app.state.interaction_modal.as_ref().unwrap().saving());
    assert!(app.dispatch(Action::SubmitModal).is_empty());
    app.dispatch(Action::CloseModal);
    assert!(app.state.interaction_modal.is_some());
    let nonce = only_pending(&app);
    app.apply(Event::InteractionFailed {
        nonce,
        reason: "Offline".into(),
    });
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(!modal.saving());
    assert_eq!(modal.fields[0].value, "Keep this answer");
    assert_eq!(modal.error.as_deref(), Some("Offline"));
    assert!(app.state.interactions.pending.is_empty());
    app.dispatch(Action::SubmitModal);
    let nonce = only_pending(&app);
    app.apply(Event::InteractionSucceeded(nonce));
    assert!(app.state.interaction_modal.is_none());
}

#[test]
fn unconfirmed_modal_submission_keeps_the_form() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 4, "custom_id": "reason", "value": "Keep this answer"
    })));
    app.dispatch(Action::SubmitModal);
    let nonce = only_pending(&app);
    app.apply(Event::InteractionSettled(nonce));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert!(!modal.saving());
    assert_eq!(modal.error.as_deref(), Some(NO_ANSWER));
    assert_eq!(modal.fields[0].value, "Keep this answer");
}

#[test]
fn bot_forms_block_the_quick_switcher() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick", "options": [{"label": "A", "value": "a"}]
    })));
    assert!(app.state.dialog_open());
    app.dispatch(Action::ToggleSwitcher);
    assert!(app.state.switcher.is_none());
    app.dispatch(Action::OpenModalSelect(0));
    app.state.interaction_modal = None;
    assert!(app.state.dialog_open());
    app.dispatch(Action::ToggleSwitcher);
    assert!(app.state.switcher.is_none());
    app.dispatch(Action::CloseSelect);
    assert!(!app.state.dialog_open());
}

#[test]
fn a_forms_text_shows_and_goes_back_as_its_kind() {
    let raw = json!({
        "id": "42", "channel_id": "7", "custom_id": "edit",
        "application": {"id": "3"}, "title": "Edit",
        "components": [
            {"type": 10, "content": "Warning: this action is permanent."},
            {"type": 1, "components": [{
                "type": 4, "custom_id": "answer", "value": "Ready"
            }]}
        ]
    });
    let modal = InteractionModal::parse(raw).unwrap();
    assert!(modal.supported);
    assert_eq!(modal.fields[0].kind, TEXT_DISPLAY);
    assert_eq!(modal.fields[0].value, "Warning: this action is permanent.");
    assert!(modal.valid());
    assert_eq!(
        modal.submitted().0,
        json!([
            {"type": 10},
            {"type": 1, "components": [{"type": 4, "custom_id": "answer", "value": "Ready"}]}
        ])
    );
}

#[test]
fn a_form_with_a_part_icebreak_cant_fill_still_shows_the_rest() {
    let modal = InteractionModal::parse(json!({
        "id": "42", "channel_id": "7", "custom_id": "edit",
        "application": {"id": "3"}, "title": "Edit",
        "components": [
            {"type": 18, "label": "Name", "component": {"type": 4, "custom_id": "name"}},
            {"type": 18, "label": "Proof", "component": {"type": 99, "custom_id": "file"}},
            {"type": 1, "components": []},
            {"type": 99}
        ]
    }))
    .unwrap();
    assert!(!modal.supported);
    assert!(!modal.valid());
    let kinds: Vec<_> = modal.fields.iter().map(|field| field.kind).collect();
    assert_eq!(kinds, [TEXT_INPUT, UNSUPPORTED, UNSUPPORTED, UNSUPPORTED]);
    assert_eq!(modal.fields[1].label, "Proof");
}

#[test]
fn a_form_icebreak_cant_read_says_so() {
    let mut app = new_application();
    with_buttons(&mut app, "d:1", &["form"]);
    app.dispatch(Action::UseButton {
        item: "d:1".into(),
        custom_id: "form".into(),
    });
    let nonce = only_pending(&app);
    app.apply(Event::InteractionModal(
        json!({"nonce": nonce, "title": "No id"}),
    ));
    assert!(app.state.interaction_modal.is_none());
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Icebreak couldn't show this app's form.")
    );
    assert!(app.state.interactions.pending.is_empty());
}

/// An app's message in #7 of server 10 with a button, by the bot
/// user 3, naming its app when `application` is given.
fn bot_message(item: &str, application: Option<&str>) -> Arc<ChatMessage> {
    Arc::new(ChatMessage {
        item: item.into(),
        sender: "discord:3".into(),
        bot: true,
        application_id: application.map(str::to_owned),
        flags: 1 << 15,
        cards: vec![chat::Card {
            rows: vec![chat::CardRow::Buttons(vec![chat::CardButton {
                label: "Approve".into(),
                style: chat::ButtonStyle::Success,
                url: None,
                custom_id: Some("approve".into()),
                sku_id: None,
                disabled: false,
            }])],
            ..Default::default()
        }],
        ..Default::default()
    })
}

fn with_messages(messages: Vec<Arc<ChatMessage>>) -> Application {
    let mut app = new_application();
    app.state.selected = Some("discord:10:7".into());
    app.state.messages = Arc::new(messages);
    app
}

/// Clicks the message `item`'s button, giving what is sent, if anything.
fn click(app: &mut Application, item: &str) -> Option<Interaction> {
    let effects = app.dispatch(Action::UseButton {
        item: item.into(),
        custom_id: "approve".into(),
    });
    match effects.as_slice() {
        [Effect::Backend(Command::Discord(DiscordCommand::Interact(interaction)))] => {
            Some(interaction.as_ref().clone())
        }
        _ => None,
    }
}

fn nonce_of(interaction: Option<Interaction>) -> String {
    interaction.unwrap().nonce().to_owned()
}

#[test]
fn a_control_names_its_app_or_else_its_bot_author() {
    // Discord's client sends the message's application_id, or else its
    // author's id, which a bot's user shares with its app.
    let mut app = with_messages(vec![
        bot_message("d:1", None),
        bot_message("d:2", Some("8")),
    ]);
    let Some(Interaction::Component {
        guild,
        channel,
        message,
        message_flags,
        application,
        component_type,
        custom_id,
        values,
        ..
    }) = click(&mut app, "d:1")
    else {
        panic!("a click goes to Discord");
    };
    assert_eq!(application, "3");
    assert_eq!(guild.as_deref(), Some("10"));
    assert_eq!((channel.as_str(), message.as_str()), ("7", "1"));
    assert_eq!(message_flags, 1 << 15);
    assert_eq!((component_type, custom_id.as_str()), (2, "approve"));
    assert_eq!(values, None);
    let Some(Interaction::Component { application, .. }) = click(&mut app, "d:2") else {
        panic!("a click goes to Discord");
    };
    assert_eq!(application, "8");
}

#[test]
fn a_waiting_control_holds_back_only_its_own_message() {
    let mut app = with_messages(vec![bot_message("d:1", None), bot_message("d:2", None)]);
    let first = nonce_of(click(&mut app, "d:1"));
    assert!(click(&mut app, "d:1").is_none(), "one at a time a message");
    assert!(click(&mut app, "d:2").is_some());
    assert!(app.state.interactions.busy("d:1"));
    assert_eq!(app.state.interactions.newest_busy(), Some("d:2"));
    app.apply(Event::InteractionSucceeded(first));
    assert!(!app.state.interactions.busy("d:1"));
    assert!(app.state.interactions.busy("d:2"));
    assert!(click(&mut app, "d:1").is_some());
}

#[test]
fn a_failed_control_says_why_under_its_message() {
    let mut app = with_messages(vec![bot_message("d:1", None)]);
    let nonce = nonce_of(click(&mut app, "d:1"));
    app.apply(Event::InteractionFailed {
        nonce: nonce.clone(),
        reason: "This interaction failed".into(),
    });
    assert_eq!(
        app.state.interaction_failed,
        Some(("d:1".into(), "This interaction failed".into()))
    );
    assert!(app.state.notice.is_none());
    // What comes after for the same nonce changes nothing.
    app.apply(Event::InteractionSettled(nonce));
    assert_eq!(
        app.state
            .interaction_failed
            .as_ref()
            .map(|(_, why)| why.as_str()),
        Some("This interaction failed")
    );
    // Trying again takes the line away.
    let nonce = nonce_of(click(&mut app, "d:1"));
    assert!(app.state.interaction_failed.is_none());
    // A bot that never answers: Discord's client says so.
    app.apply(Event::InteractionSettled(nonce));
    assert_eq!(
        app.state.interaction_failed,
        Some(("d:1".into(), NO_ANSWER.into()))
    );
}

#[test]
fn a_form_takes_the_server_of_the_control_that_asked_for_it() {
    let mut app = with_messages(vec![bot_message("d:1", None)]);
    let nonce = nonce_of(click(&mut app, "d:1"));
    // Discord's INTERACTION_MODAL_CREATE names no server.
    let form = |nonce: &str| {
        json!({
            "id": "42", "channel_id": "7", "custom_id": "rollback", "nonce": nonce,
            "application": {"id": "3"}, "title": "Roll back",
            "components": [{"type": 18, "label": "Why", "component": {"type": 4, "custom_id": "why", "style": 2}}]
        })
    };
    app.apply(Event::InteractionModal(form(&nonce)));
    assert!(!app.state.interactions.busy("d:1"));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.guild_id.as_deref(), Some("10"));
    assert_eq!(modal.title, "Roll back");
    // Submitting it incomplete says so in the form, until it's filled.
    assert!(app.dispatch(Action::SubmitModal).is_empty());
    assert!(
        app.state
            .interaction_modal
            .as_ref()
            .unwrap()
            .error
            .is_some()
    );
    app.dispatch(Action::SetModalField {
        index: 0,
        value: "Broke the login".into(),
    });
    assert!(
        app.state
            .interaction_modal
            .as_ref()
            .unwrap()
            .error
            .is_none()
    );
    let sent = app.dispatch(Action::SubmitModal);
    let [Effect::Backend(Command::Discord(DiscordCommand::Interact(interaction)))] =
        sent.as_slice()
    else {
        panic!("the form is sent");
    };
    let Interaction::Modal {
        nonce,
        guild,
        application,
        components,
        ..
    } = interaction.as_ref()
    else {
        panic!("a form's interaction");
    };
    assert_eq!(guild.as_deref(), Some("10"));
    assert_eq!(application, "3");
    assert_eq!(
        *components,
        json!([{"type": 18, "component": {"type": 4, "custom_id": "why", "value": "Broke the login"}}])
    );
    assert!(app.state.interaction_modal.as_ref().unwrap().saving());
    app.apply(Event::InteractionSucceeded(nonce.clone()));
    assert!(app.state.interaction_modal.is_none());
    // One that comes after its control stopped waiting still opens,
    // in the server of its channel.
    app.state.rooms = vec![Arc::new(preview_room("discord:10:7", "general", false, 0))];
    app.apply(Event::InteractionModal(form("long gone")));
    let modal = app.state.interaction_modal.as_ref().unwrap();
    assert_eq!(modal.guild_id.as_deref(), Some("10"));
}

#[cfg(feature = "discord")]
#[test]
fn message_and_modal_channel_selects_only_offer_allowed_types() {
    use icebreak_discord::{
        ready::{Category, Channel, Server},
        service::Snapshot,
    };
    let mut app = Application {
        discord: Some(Arc::new(Snapshot {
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
        })),
        ..Default::default()
    };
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
        cards: vec![chat::Card {
            rows: vec![chat::CardRow::Select {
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
    app.dispatch(Action::OpenSelect {
        item: "d:1".into(),
        custom_id: "channel".into(),
    });
    let menu = app.state.select_menu.as_ref().unwrap();
    assert_eq!(
        menu.choices
            .iter()
            .map(|choice| choice.value.as_str())
            .collect::<Vec<_>>(),
        ["0"]
    );
    app.dispatch(Action::CloseSelect);
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 8, "custom_id": "channel", "channel_types": [2, 13]
    })));
    app.dispatch(Action::OpenModalSelect(0));
    let menu = app.state.select_menu.as_ref().unwrap();
    assert_eq!(
        menu.choices
            .iter()
            .map(|choice| choice.value.as_str())
            .collect::<Vec<_>>(),
        ["2", "13"]
    );
    app.dispatch(Action::CloseSelect);
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 8, "custom_id": "category", "channel_types": [4]
    })));
    app.dispatch(Action::OpenModalSelect(0));
    let choices = &app.state.select_menu.as_ref().unwrap().choices;
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].value, "4");
    assert_eq!(choices[0].label, "Projects");
    app.dispatch(Action::ToggleSelect(0));
    app.dispatch(Action::SubmitSelect);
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
    let current = icebreak_discord::message::nonce().parse::<u64>().unwrap();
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

/// A bot's message in #7 of server 10 with a menu `id` of options a, b
/// and c, which picks `max` of them.
fn with_menu(app: &mut Application, id: &str, max: u64) {
    app.state.selected = Some("discord:10:7".into());
    let option = |value: &str| chat::CardOption {
        label: value.to_uppercase(),
        value: value.into(),
        description: None,
        default: value == "a",
        emoji: (value == "b").then(|| ":party:".into()),
    };
    app.state.messages = Arc::new(vec![Arc::new(ChatMessage {
        item: "d:1".into(),
        sender: "discord:3".into(),
        bot: true,
        cards: vec![chat::Card {
            rows: vec![chat::CardRow::Select {
                text: "A".into(),
                disabled: false,
                kind: 3,
                custom_id: id.into(),
                options: ["a", "b", "c"].into_iter().map(option).collect(),
                defaults: vec![],
                channel_types: vec![],
                min_values: 1,
                max_values: max,
            }],
            ..Default::default()
        }],
        ..Default::default()
    })]);
}

/// The values the one interaction sent picks.
fn sent_values(effects: &[Effect]) -> Vec<String> {
    let [Effect::Backend(Command::Discord(DiscordCommand::Interact(interaction)))] = effects else {
        panic!("one interaction is sent");
    };
    let Interaction::Component {
        values: Some(values),
        ..
    } = interaction.as_ref()
    else {
        panic!("a menu's pick");
    };
    values.clone()
}

#[test]
fn a_single_menu_sends_its_pick_at_once() {
    let mut app = new_application();
    with_menu(&mut app, "env", 1);
    app.dispatch(Action::OpenSelect {
        item: "d:1".into(),
        custom_id: "env".into(),
    });
    let menu = app.state.select_menu.as_ref().unwrap();
    assert_eq!(menu.choices[1].emoji, ":party:");
    assert_eq!(menu.initial, ["a"]);
    // The option already picked closes it, sending nothing.
    assert!(app.dispatch(Action::ToggleSelect(0)).is_empty());
    assert!(app.state.select_menu.is_none());
    app.dispatch(Action::OpenSelect {
        item: "d:1".into(),
        custom_id: "env".into(),
    });
    let effects = app.dispatch(Action::ToggleSelect(1));
    assert_eq!(sent_values(&effects), ["b"]);
    assert!(app.state.select_menu.is_none());
    assert!(app.state.interactions.busy("d:1"));
}

#[test]
fn a_menu_of_several_sends_when_it_closes_if_its_picks_changed() {
    let mut app = new_application();
    with_menu(&mut app, "checks", 3);
    let open = |app: &mut Application| {
        app.dispatch(Action::OpenSelect {
            item: "d:1".into(),
            custom_id: "checks".into(),
        })
    };
    open(&mut app);
    // Unchanged: nothing goes.
    assert!(app.dispatch(Action::CloseSelect).is_empty());
    open(&mut app);
    // Fewer than it takes: nothing goes either.
    app.dispatch(Action::ToggleSelect(0));
    assert!(app.state.select_menu.is_some());
    assert!(app.dispatch(Action::CloseSelect).is_empty());
    assert!(app.state.select_menu.is_none());
    open(&mut app);
    app.dispatch(Action::ToggleSelect(2));
    let effects = app.dispatch(Action::CloseSelect);
    assert_eq!(sent_values(&effects), ["a", "c"]);
}

#[test]
fn a_forms_single_menu_takes_its_pick_and_closes() {
    let mut app = new_application();
    app.state.interaction_modal = Some(modal_with(json!({
        "type": 3, "custom_id": "pick",
        "options": [{"label": "A", "value": "a"}, {"label": "B", "value": "b", "emoji": {"name": "🅱️"}}]
    })));
    app.dispatch(Action::OpenModalSelect(0));
    assert_eq!(
        app.state.select_menu.as_ref().unwrap().choices[1].emoji,
        "🅱️"
    );
    assert!(app.dispatch(Action::ToggleSelect(1)).is_empty());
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
        app.dispatch(Action::SetModalField {
            index,
            value: value.into(),
        });
    };
    set(&mut app, 1, "s");
    set(&mut app, 1, "nothing offered");
    for value in ["chat", "calls", "bots", "chat"] {
        set(&mut app, 2, value);
    }
    set(&mut app, 3, "");
    app.dispatch(Action::AddModalFiles {
        index: 4,
        files: vec![
            "/tmp/a.png".into(),
            "/tmp/b.png".into(),
            "/tmp/c.png".into(),
        ],
    });
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Screenshots takes up to 2 files.")
    );
    app.dispatch(Action::RemoveModalFile { index: 4, file: 0 });
    app.dispatch(Action::AddModalFiles {
        index: 5,
        files: vec!["/tmp/log.txt".into()],
    });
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
    let effects = app.dispatch(Action::SubmitModal);
    let [Effect::Backend(Command::Discord(DiscordCommand::Interact(interaction)))] =
        effects.as_slice()
    else {
        panic!("the form is sent");
    };
    assert!(matches!(interaction.as_ref(), Interaction::Modal { files, .. } if files.len() == 2));
}
