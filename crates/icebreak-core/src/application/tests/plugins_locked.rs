//! FakeNitro in the application: what a plugin that asks for locked emoji
//! and stickers gets from the composer.

use super::plugins_more::ask;
use super::*;
use icebreak_plugins_ui::slots::Slots;
use icebreak_plugins_ui::ui::PluginName;

/// FakeNitro's host side: while a plugin asks for them, the emoji and
/// stickers this account can't use are offered in the composer's picker and
/// suggestions, a send names them to the hook as Discord's markup, and a
/// picked sticker goes through the hook as a draft of its own, its answer's
/// text sent in its place. Reactions keep Discord's rule.
#[test]
#[cfg(feature = "discord")]
fn a_plugin_has_locked_emoji_and_stickers_offered_and_named_to_its_hook() {
    use icebreak_discord_proto::ready::{Channel, Emoji, Server};
    use icebreak_plugins_ui::prefs::{PickerOptions, Pref};
    use icebreak_protocol::chat::{ExpressionCommand, RoomCommand};
    use std::sync::Arc;
    let backend = |effects: Vec<Effect>| -> Vec<Command> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(command) => Some(command),
                _ => None,
            })
            .collect()
    };
    let text_sent = |sent: &[Command]| -> Vec<String> {
        sent.iter()
            .filter_map(|command| match command {
                Command::Room(RoomCommand::Send { body, files, .. }) if files.is_empty() => {
                    Some(body.clone())
                }
                _ => None,
            })
            .collect()
    };
    let stickers_sent = |sent: &[Command]| -> Vec<String> {
        sent.iter()
            .filter_map(|command| match command {
                Command::Expressions(ExpressionCommand::SendSticker { id, .. }) => Some(id.clone()),
                _ => None,
            })
            .collect()
    };
    let emoji = |id: &str, name: &str, animated, available| Emoji {
        id: id.into(),
        name: name.into(),
        animated,
        available,
    };
    let mut app = connected();
    // No Nitro: "Test"'s still emoji are usable in its channel, its animated
    // one and the one its boosts no longer cover aren't; "Other"'s aren't.
    app.apply(discord_event(icebreak_discord_api::service::Snapshot {
        status: icebreak_discord_api::service::Status::Online,
        servers: vec![
            MarkedServer::from(Server {
                id: "10".into(),
                name: "Test".into(),
                text_channels: vec![Channel {
                    id: "21".into(),
                    name: "general".into(),
                    ..Default::default()
                }],
                emojis: vec![
                    emoji("3", "dance", true, true),
                    emoji("4", "pog", false, true),
                    emoji("6", "gone", false, false),
                ]
                .into(),
                ..Default::default()
            }),
            MarkedServer::from(Server {
                id: "30".into(),
                name: "Other".into(),
                emojis: vec![
                    emoji("5", "wave", false, true),
                    emoji("8", "pog", false, true),
                ]
                .into(),
                stickers: Arc::new(vec![icebreak_discord_proto::stickers::Sticker {
                    id: "7".into(),
                    name: "Hi".into(),
                    format: 1,
                    unavailable: false,
                    ..Default::default()
                }]),
                ..Default::default()
            }),
        ],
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
    app.state.plugin_slots = Some(Box::new(Slots::new(vec![PluginName {
        id: "com.example.picky".into(),
        name: "Picky".into(),
    }])));
    let room = Some("discord:10:21");
    let usable = |sets: &[icebreak_model::chat::EmojiSet]| -> Vec<String> {
        let mut ids: Vec<String> = sets
            .iter()
            .flat_map(|set| &set.emoji)
            .filter(|emoji| emoji.usable)
            .map(|emoji| emoji.id.clone())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(usable(&app.chat_emoji_sets_for(room)), ["4"]);
    assert_eq!(
        app.locked_emoji_in("discord:10:21", "hi :wave~1:"),
        ("hi :wave~1:".to_owned(), Vec::new()),
        "nothing is named while no plugin asks"
    );
    app.dispatch(Action::Picker(PickerAction::OpenStickers));
    assert!(
        stickers_sent(&backend(
            app.dispatch(Action::Picker(PickerAction::PickSticker("7".into())))
        ))
        .is_empty(),
        "another server's sticker can't go without Nitro"
    );

    ask(
        &mut app,
        Pref::Picker(Some(PickerOptions {
            locked_emoji: Some(true),
            locked_stickers: Some(true),
            ..PickerOptions::default()
        })),
    );
    // Every emoji offered, the uncovered one too; a reaction keeps the rule.
    assert_eq!(
        usable(&app.chat_emoji_sets_for(room)),
        ["3", "4", "5", "6", "8"]
    );
    assert_eq!(usable(&app.emoji_sets_for(room)), ["4"]);
    assert_eq!(usable(&app.chat_usable_emoji()), ["3", "4", "5", "6", "8"]);

    assert_eq!(
        app.composer_text("wave:5"),
        ":wave~1:",
        "Unicode has :wave:"
    );
    assert_eq!(app.composer_text("pog:4"), ":pog:");

    // A send names the locked ones as Discord's markup; a name usable here
    // stays the usable one's, and code is left alone.
    let (body, locked) = app.locked_emoji_in(
        "discord:10:21",
        "hi :wave~1: :dance: :pog: `:wave~1:` :gone:",
    );
    assert_eq!(body, "hi <:wave:5> <a:dance:3> :pog: `:wave~1:` <:gone:6>");
    let named: Vec<(&str, &str, bool, &str)> = locked
        .iter()
        .map(|emoji| {
            (
                emoji.id.as_str(),
                emoji.name.as_str(),
                emoji.animated,
                emoji.server.as_str(),
            )
        })
        .collect();
    assert_eq!(
        named,
        [
            ("3", "dance", true, "10"),
            ("6", "gone", false, "10"),
            ("5", "wave", false, "30")
        ]
    );
    // Sent with no plugin to rewrite it, the markup goes as written.
    app.dispatch(Action::SetDraft("hi :wave~1: :pog:".into()));
    let sent = backend(app.dispatch(Action::Send));
    assert_eq!(text_sent(&sent), ["hi <:wave:5> <:pog:4>"]);
    app.dispatch(Action::Picker(PickerAction::OpenStickers));
    assert!(
        backend(app.dispatch(Action::Picker(PickerAction::PickSticker("7".into())))).is_empty()
    );
    assert!(app.state.stickers.open, "the pending send keeps its slot");
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "discord:10:21".into(),
        body: "hi <:wave:5> <:pog:4>".into(),
        result: Ok(()),
    }));

    // A locked sticker is offered, and with no chain to run it goes as it
    // was picked, as a chain that fails lets it.
    app.dispatch(Action::Picker(PickerAction::OpenStickers));
    assert!(app.state.stickers.unlocked);
    assert_eq!(app.state.stickers.locked_server(false, "7"), Some("30"));
    let sent = backend(app.dispatch(Action::Picker(PickerAction::PickSticker("7".into()))));
    assert_eq!(stickers_sent(&sent), ["7"]);

    // The chain's answer: the sticker taken out, its link in its place, sent
    // as a message of its own; the composer's text stays.
    app.dispatch(Action::SetDraft("still typing".into()));
    let link = "[Hi](https://media.discordapp.net/stickers/7.png?size=160&name=Hi&lossless=true)";
    let answered = |stickers: Vec<String>| icebreak_plugin_api::hook::Draft {
        room: "discord:10:21".into(),
        body: link.into(),
        stickers: Some(stickers),
        ..Default::default()
    };
    app.plugins_sticker_decided(
        "discord:10:21".into(),
        icebreak_app_state::plugins::state::PreSend::Held { id: 1 },
    );
    assert_eq!(app.state.draft(), "still typing");
    app.dispatch(Action::Picker(PickerAction::OpenStickers));
    assert!(
        backend(app.dispatch(Action::Picker(PickerAction::PickSticker("7".into())))).is_empty()
    );
    assert!(app.state.stickers.open, "the pending send keeps its slot");
    let sent = backend(app.apply(Event::Plugin(PluginEvent::News(
        icebreak_app_plugins::News::Notice(icebreak_app_state::plugins::state::Notice::SendReady {
            id: 1,
            draft: answered(Vec::new()),
        }),
    ))));
    assert_eq!(text_sent(&sent), [link]);
    assert!(stickers_sent(&sent).is_empty());
    assert_eq!(app.state.draft(), "still typing");
    app.dispatch(Action::SetDraft(link.into()));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "discord:10:21".into(),
        body: link.into(),
        result: Ok(()),
    }));
    assert_eq!(app.state.draft(), link, "even an identical draft stays");
    app.dispatch(Action::SetDraft("still typing".into()));
    // One that keeps the sticker sends it.
    app.plugins_sticker_decided(
        "discord:10:21".into(),
        icebreak_app_state::plugins::state::PreSend::Held { id: 2 },
    );
    assert_eq!(app.state.draft(), "still typing");
    let sent = backend(app.apply(Event::Plugin(PluginEvent::News(
        icebreak_app_plugins::News::Notice(icebreak_app_state::plugins::state::Notice::SendReady {
            id: 2,
            draft: icebreak_plugin_api::hook::Draft {
                body: String::new(),
                ..answered(vec!["7".into()])
            },
        }),
    ))));
    assert_eq!(stickers_sent(&sent), ["7"]);
    assert!(text_sent(&sent).is_empty());
}
