use super::*;

pub(in crate::discord_text) fn message(id: &str, nonce: Option<&str>) -> Message {
    Message {
        id: id.into(),
        channel_id: "11".into(),
        nonce: nonce.map(Into::into),
        author_id: "1".into(),
        content: id.into(),
        ..Default::default()
    }
}

#[test]
fn unavailable_discord_fails_the_interaction_with_its_nonce() {
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    without(
        Command::Apps(AppsCommand::Interact(Box::new(
            icebreak_protocol::chat::Interaction::Modal {
                nonce: "click".into(),
                guild: None,
                channel: "1".into(),
                application: "2".into(),
                id: "3".into(),
                custom_id: "form".into(),
                components: serde_json::json!([]),
                files: Vec::new(),
            },
        ))),
        "Offline",
        &events,
    );
    assert!(
        matches!(received.try_recv(), Ok(Event::Apps(AppsEvent::InteractionFailed { nonce, reason })) if nonce == "click" && reason == "Offline")
    );
}

#[test]
fn answers_discord_commands_while_discord_is_away() {
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let why = "Discord couldn't start: the credential store is locked";
    // What dialogs wait for fails, so they stop waiting.
    for command in [
        Command::from(PeopleCommand::AddFriend {
            username: "ann".into(),
        }),
        AccountCommand::SetCustomStatus(None).into(),
        PeopleCommand::Profile {
            room: "discord:10:11".into(),
            user: "2".into(),
            effect: false,
            frame: false,
            badges: false,
        }
        .into(),
    ] {
        without(command, why, &events);
    }
    assert!(matches!(
        received.try_recv(),
        Ok(Event::People(PeopleEvent::FriendAdded(Err(error)))) if error == why
    ));
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Account(Network::Discord, AccountEvent::CustomStatusSet(Err(error)))) if error == why
    ));
    assert!(matches!(
        received.try_recv(),
        Ok(Event::People(PeopleEvent::Profile { result: Err(error), .. })) if error == why
    ));
    // So does a window of older messages the timeline waits for.
    without(
        Command::Room(RoomCommand::Around {
            room: "discord:10:11".into(),
            item: "d:5".into(),
        }),
        why,
        &events,
    );
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Room(RoomEvent::RoomError { .. }))
    ));
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Room(RoomEvent::HistoryLoaded {
            direction: Direction::Around,
            history: History::Failed,
            ..
        }))
    ));
}

#[test]
fn live_events_echoes_and_failed_sends() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(
        Load::Latest,
        shown(vec![message("3", None), message("5", None)]),
    );
    assert!(
        open.shown.complete,
        "a short first page is the whole channel"
    );
    assert!(open.live(&Live::Created(message("7", None))));
    assert!(!open.live(&Live::Created(Message {
        channel_id: "12".into(),
        ..message("8", None)
    })));
    assert!(open.live(&Live::Reaction {
        channel: "11".into(),
        message: "7".into(),
        key: "👍".into(),
        emoji: "👍".into(),
        animated: false,
        me: true,
        added: true,
        user: String::new(),
    }));
    let edited = Message {
        content: "changed".into(),
        edited: true,
        ..message("7", None)
    };
    open.edited(edited);
    let seven = &open.shown.messages[&7];
    assert_eq!(
        (seven.content.as_str(), seven.reactions.len()),
        ("changed", 1)
    );
    assert!(open.live(&Live::Deleted {
        channel: "11".into(),
        id: "3".into()
    }));
    let order: Vec<_> = open.shown.messages.keys().copied().collect();
    assert_eq!(order, [5, 7]);

    // A send that failed can be cancelled; one that arrives replaces its echo.
    for nonce in ["100", "101"] {
        open.sent.insert(nonce.into());
        open.pending.push(Pending {
            nonce: nonce.into(),
            body: "hi".into(),
            reply: None,
            options: Default::default(),
            files: vec![],
            failed: false,
            upload_percent: 0,
        });
    }
    assert!(!open.cancel("n:100"), "still sending");
    assert_eq!(
        open.sent("100", Err("refused".into())),
        Some("refused".into())
    );
    assert!(open.cancel("n:100"));
    assert!(open.live(&Live::Created(message("9", Some("101")))));
    assert!(open.pending.is_empty());
    assert_eq!(sent_id("d:9"), Some("9"));
    assert_eq!(sent_id("n:101"), None);
}

pub(in crate::discord_text) fn ids(open: &OpenChannel) -> Vec<u64> {
    open.shown.messages.keys().copied().collect()
}

/// A page as Discord sends it, when Icebreak shows every message on it.
pub(in crate::discord_text) fn shown(messages: Vec<Message>) -> Page {
    Page {
        oldest: messages.first().map(Message::order),
        full: messages.len() >= icebreak_discord_api::api::PAGE,
        newest: false,
        messages,
    }
}

/// A page of messages with these snowflakes, oldest first.
pub(in crate::discord_text) fn page(ids: impl IntoIterator<Item = u64>) -> Vec<Message> {
    ids.into_iter()
        .map(|id| message(&id.to_string(), None))
        .collect()
}
