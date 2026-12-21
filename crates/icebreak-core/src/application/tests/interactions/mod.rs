use super::*;
use icebreak_app_state::state::interactions::{
    CHECKBOX, CHECKBOX_GROUP, FILE_UPLOAD, InteractionModal, NO_ANSWER, RADIO_GROUP, TEXT_DISPLAY,
    TEXT_INPUT, UNSUPPORTED, interaction_nonce,
};
use icebreak_model::chat::{ButtonStyle, Card, CardButton, CardOption, CardRow};
use icebreak_protocol::chat::Interaction;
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
        cards: vec![Card {
            rows: vec![CardRow::Buttons(
                ids.iter()
                    .map(|id| CardButton {
                        label: id.to_string(),
                        style: ButtonStyle::Primary,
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

/// An app's message in #7 of server 10 with a button, by the bot
/// user 3, naming its app when `application` is given.
fn bot_message(item: &str, application: Option<&str>) -> Arc<ChatMessage> {
    Arc::new(ChatMessage {
        item: item.into(),
        sender: "discord:3".into(),
        bot: true,
        application_id: application.map(str::to_owned),
        flags: 1 << 15,
        cards: vec![Card {
            rows: vec![CardRow::Buttons(vec![CardButton {
                label: "Approve".into(),
                style: ButtonStyle::Success,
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
    let effects = app.dispatch(Action::Overlay(OverlayAction::UseButton {
        item: item.into(),
        custom_id: "approve".into(),
    }));
    match effects.as_slice() {
        [Effect::Backend(Command::Apps(AppsCommand::Interact(interaction)))] => {
            Some(interaction.as_ref().clone())
        }
        _ => None,
    }
}

fn nonce_of(interaction: Option<Interaction>) -> String {
    interaction.unwrap().nonce().to_owned()
}

/// A bot's message in #7 of server 10 with a menu `id` of options a, b
/// and c, which picks `max` of them.
fn with_menu(app: &mut Application, id: &str, max: u64) {
    app.state.selected = Some("discord:10:7".into());
    let option = |value: &str| CardOption {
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
        cards: vec![Card {
            rows: vec![CardRow::Select {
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
    let [Effect::Backend(Command::Apps(AppsCommand::Interact(interaction)))] = effects else {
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

mod forms;
mod selects;
