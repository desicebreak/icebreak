//! Headless tests for bot interactions/modals, Inbox (Unreads & Mentions),
//! MFA verification prompts, the error dialog and banners, and Alt+Left/Right history.

use std::sync::Arc;

use icebreak_app_state::{Action, DiscordStopped, MfaPrompt, SelectChoice, SelectMenu};
use icebreak_model::chat::{
    ButtonStyle, Card, CardButton, CardOption, CardRow, ChatMessage, UnreadPage,
};
use icebreak_model::network::Network;
use icebreak_protocol::chat::{AccountEvent, Event, MfaMethod};
use rune::{Key, KeyEvent, Mods, Runtime};

use super::{press, preview};
use crate::window::Window;

fn escape(runtime: &mut Runtime<Window>) {
    runtime.key(KeyEvent {
        key: Key::Escape,
        mods: Mods::default(),
    });
    runtime.frame(1.0 / 60.0);
}

fn type_into(runtime: &mut Runtime<Window>, text: &str) {
    for ch in text.chars() {
        runtime.key(KeyEvent {
            key: Key::Text(ch.to_string()),
            mods: Mods::default(),
        });
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn message_component_cards_link_button_and_select_modal_work() {
    let mut runtime = preview();
    let item = {
        let messages = Arc::make_mut(&mut runtime.state.client.app.state.messages);
        let msg = Arc::make_mut(messages.last_mut().expect("message"));
        msg.cards.push(Card {
            framed: true,
            color: Some(0x5865F2),
            from_embed: false,
            spoiler: false,
            rows: vec![
                CardRow::Text {
                    text: "Pick an action".into(),
                    beside: None,
                },
                CardRow::Buttons(vec![CardButton {
                    label: "example.net".into(),
                    style: ButtonStyle::Link,
                    url: Some("https://example.org/bot".into()),
                    custom_id: None,
                    sku_id: None,
                    disabled: false,
                }]),
                CardRow::Select {
                    text: "Choose role".into(),
                    disabled: false,
                    kind: 3,
                    custom_id: "role-select".into(),
                    options: vec![CardOption {
                        label: "Rustacean".into(),
                        value: "rust".into(),
                        description: Some("Systems dev".into()),
                        default: false,
                        emoji: None,
                    }],
                    defaults: vec![],
                    channel_types: vec![],
                    min_values: 1,
                    max_values: 1,
                },
            ],
        });
        msg.item.clone()
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    // A link button whose label names another site asks before leaving.
    press(&mut runtime, &format!("comp/btn/{item}/0/1/0"));
    assert_eq!(
        runtime.state.leaving.as_deref(),
        Some("icebreak:leave-as/example.net/https://example.org/bot")
    );
    escape(&mut runtime);
    assert!(runtime.state.leaving.is_none());

    // Open a select menu modal, filter it, and close on Escape.
    runtime.state.client.app.state.select_menu = Some(SelectMenu {
        item,
        room: runtime
            .state
            .client
            .state()
            .selected
            .clone()
            .unwrap_or_default(),
        custom_id: "role-select".into(),
        kind: 3,
        label: "Choose role".into(),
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
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("select/modal").is_some());
    press(&mut runtime, "select/choice/0");
    assert!(
        runtime
            .state
            .client
            .state()
            .select_menu
            .as_ref()
            .is_some_and(|m| m.choices[0].selected)
    );
    // A search nothing matches says so.
    assert!(runtime.find("select/empty").is_none());
    runtime
        .state
        .client
        .app
        .state
        .select_menu
        .as_mut()
        .expect("open")
        .query = "zzz".into();
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("select/empty").is_some());
    escape(&mut runtime);
    assert!(runtime.state.client.state().select_menu.is_none());
}

#[test]
fn inbox_panel_shows_unreads_and_mentions_and_closes_on_escape() {
    let mut runtime = preview();
    let room_id = {
        let state = &mut runtime.state.client.app.state;
        let first = Arc::make_mut(&mut state.rooms[0]);
        first.unread = 2;
        let rid = first.id.clone();
        state.unreads.insert(
            rid.clone(),
            Some(Ok(UnreadPage {
                messages: vec![ChatMessage {
                    id: "u1".into(),
                    item: "e:u1".into(),
                    author: "Sam".into(),
                    body: "Unread ping!".into(),
                    ..ChatMessage::default()
                }],
                more: false,
            })),
        );
        state.recent_mentions = Arc::new(vec![(
            rid.clone(),
            Arc::new(ChatMessage {
                id: "m1".into(),
                item: "e:m1".into(),
                author: "Alex".into(),
                body: "@you check this out".into(),
                ..ChatMessage::default()
            }),
        )]);
        rid
    };
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);

    press(&mut runtime, "inbox/toggle");
    assert!(runtime.find("inbox/panel").is_some());
    assert!(runtime.find(&format!("inbox/unread/{room_id}")).is_some());

    press(&mut runtime, "inbox/tab-mentions");
    assert!(
        runtime
            .find(&format!("inbox/mention/{room_id}/e:m1"))
            .is_some()
    );

    escape(&mut runtime);
    assert!(!runtime.state.inbox_ui.open);
}

#[test]
fn mfa_modal_switches_methods_handles_backup_warning_and_cancels() {
    let mut runtime = preview();
    runtime.state.client.apply(Event::Account(
        Network::Discord,
        AccountEvent::MfaRequired {
            id: 42,
            methods: vec![MfaMethod::App, MfaMethod::Backup],
        },
    ));
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("mfa/modal").is_some());

    // Enter a 6-digit authenticator code.
    press(&mut runtime, "mfa/code");
    type_into(&mut runtime, "123456");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .mfa
            .first()
            .map(|p: &MfaPrompt| p.code.as_str()),
        Some("123456")
    );

    // Switch to backup code method -> backup warning shows -> confirm warning.
    press(&mut runtime, "mfa/choose-other");
    assert!(runtime.find("mfa/method/backup").is_some());
    press(&mut runtime, "mfa/method/backup");
    assert!(runtime.find("mfa/confirm-warning").is_some());
    // Discord holds the button back for ten seconds.
    for _ in 0..11 {
        runtime.frame(1.0);
    }
    press(&mut runtime, "mfa/confirm-warning");
    assert!(runtime.find("mfa/code").is_some());

    escape(&mut runtime);
    assert!(runtime.state.client.state().mfa.is_empty());
}

#[test]
fn errors_show_once_in_a_dialog_one_at_a_time() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.show_error("Couldn't save your Favorites");
    state.discord_mut().stopped = Some(DiscordStopped {
        reason: "Session expired".into(),
        relink: true,
        seen: false,
    });
    state.voice.error = Some("Microphone unavailable".into());
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    // Only the dialog says it: no banner, and nothing in the call's dock.
    assert!(runtime.find("problem/dialog").is_some());
    for elsewhere in ["banner/notice", "banner/discord-stopped", "voice/error"] {
        assert!(runtime.find(elsewhere).is_none(), "{elsewhere}");
    }

    // The call's error, then the notice, then Discord's.
    press(&mut runtime, "problem/close");
    let state = runtime.state.client.state();
    assert!(state.voice.error.is_none() && state.notice.is_some());
    assert!(runtime.find("problem/relink").is_none());
    escape(&mut runtime);
    assert!(runtime.state.client.state().notice.is_none());
    assert!(runtime.find("problem/relink").is_some());

    // Discord stays disconnected, so a banner takes over from the dialog.
    press(&mut runtime, "problem/close");
    assert!(runtime.find("problem/dialog").is_none());
    assert!(runtime.find("banner/discord-stopped").is_some());
    assert!(runtime.find("banner/relink").is_some());
}

#[test]
fn news_is_a_banner_that_dismiss_closes() {
    let mut runtime = preview();
    let state = &mut runtime.state.client.app.state;
    state.show_news("Message forwarded.");
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("banner/notice").is_some());
    assert!(runtime.find("problem/dialog").is_none());
    press(&mut runtime, "banner/notice-dismiss");
    assert!(runtime.state.client.state().notice.is_none());
}

#[test]
fn alt_arrows_walk_navigation_history() {
    let mut runtime = preview();
    let state = runtime.state.client.state();
    let first = state.selected.clone().expect("selected room");
    let second = (state.rooms.iter())
        .find(|r| r.id != first && !r.voice)
        .expect("second room")
        .id
        .clone();

    // Navigate to another room and walk back/forward with Alt+Left / Alt+Right.
    runtime.state.dispatch(Action::SelectRoom(second.clone()));
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some(second.as_str())
    );

    runtime.key(KeyEvent {
        key: Key::Left,
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    });
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some(first.as_str())
    );

    runtime.key(KeyEvent {
        key: Key::Right,
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    });
    runtime.frame(1.0 / 60.0);
    assert_eq!(
        runtime.state.client.state().selected.as_deref(),
        Some(second.as_str())
    );
}
