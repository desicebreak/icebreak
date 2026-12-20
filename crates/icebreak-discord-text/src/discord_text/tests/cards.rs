use super::*;
use icebreak_protocol::chat::History;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn forwards_with_the_message_added_and_refuses_what_cant_go() {
    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let mut live = discord.live();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    let latest = discord
        .history(
            FAKE_GUILD,
            FAKE_GENERAL,
            icebreak_discord_api::api::Span::Latest,
        )
        .await
        .unwrap();
    let original = latest
        .messages
        .iter()
        .rfind(|message| message.forwardable && !message.content.is_empty())
        .unwrap();
    let mut forward = |item: String, target: &str, note: Option<String>| {
        let command = Command::Room(RoomCommand::Forward {
            request: 1,
            room: room.clone(),
            item,
            target: target.into(),
            note,
            silent: false,
        });
        self::command(command, Ok(&discord), &mut channels, &done, &events);
    };
    let mut answer = async || {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                if let Event::Room(RoomEvent::Forwarded { result, .. }) =
                    received.recv().await.unwrap()
                {
                    return result;
                }
            }
        })
        .await
        .expect("timed out waiting for Discord")
    };
    forward(
        format!("d:{}", original.id),
        &room,
        Some("look at this".into()),
    );
    assert_eq!(answer().await, Ok(()));
    // The forward first, then the message added; other tests post too.
    let mut shown = vec![];
    while shown.len() < 2 {
        match live.recv().await {
            Ok(Live::Created(message))
                if message.forwarded && message.content == original.content =>
            {
                shown.push(message);
            }
            Ok(Live::Created(message)) if message.content == "look at this" => shown.push(message),
            _ => {}
        }
    }
    assert!(shown[0].forwarded && shown[0].content == original.content);
    assert_eq!(shown[1].content, "look at this");
    // Nothing goes with a message added too long, nor into Matrix.
    forward(
        format!("d:{}", original.id),
        &room,
        Some("a".repeat(MAX_CHARS + 1)),
    );
    assert!(matches!(answer().await, Err(ForwardFailure::Forward(_))));
    forward(format!("d:{}", original.id), "!room:example.org", None);
    assert!(matches!(answer().await, Err(ForwardFailure::Forward(_))));
    // Nor a message Discord doesn't have.
    forward("d:1".into(), &room, None);
    assert!(matches!(answer().await, Err(ForwardFailure::Forward(_))));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_servers_card_shows_how_many_of_its_members_are_online() {
    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let server = discord::server_id(FAKE_GUILD);
    command(
        Command::Server(ServerCommand::ServerPreview {
            server: server.clone(),
        }),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let answer = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::Server(ServerEvent::ServerPreview {
                server: asked,
                result,
            }) = received.recv().await.unwrap()
                && asked == server
            {
                return result;
            }
        }
    })
    .await
    .expect("timed out waiting for Discord");
    let preview = answer.expect("what the server's card shows");
    assert_eq!(preview.online, Some(3), "Dave is offline");
    assert!(!preview.discoverable, "the fake lists no DISCOVERABLE");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_server_tags_card_shows_its_servers_profile() {
    let discord = fake_discord().await;
    let (done, _finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let server = discord::server_id(FAKE_GUILD);
    command(
        Command::Server(ServerCommand::TagServer {
            server: server.clone(),
        }),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let answer = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Event::Server(ServerEvent::TagServer {
                server: asked,
                result,
            }) = received.recv().await.unwrap()
                && asked == server
            {
                return result;
            }
        }
    })
    .await
    .expect("timed out waiting for Discord");
    let shown = answer
        .expect("what the tag's card shows")
        .expect("its profile");
    assert_eq!(shown.name, "Server");
    assert!(shown.icon.is_some());
    assert_eq!(shown.online, Some(1));
}

#[test]
fn a_message_too_long_names_the_accounts_own_limit() {
    use super::too_long;
    assert!(
        too_long(icebreak_discord_api::api::message_limit(0))
            .ends_with("at most 2,000 characters.")
    );
    assert!(
        too_long(icebreak_discord_api::api::message_limit(2))
            .ends_with("at most 4,000 characters.")
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn an_apps_answer_says_who_used_which_command() {
    use icebreak_discord_proto::message::{CHAT_INPUT, Interaction, USER_COMMAND};
    let discord = fake_discord().await;
    let snapshot = discord.snapshots().borrow().clone();
    let server = snapshot
        .servers
        .iter()
        .find(|server| server.id == FAKE_GUILD)
        .map(|server| &*server.server);
    let answer = |interaction: Interaction| Message {
        interaction: Some(Box::new(interaction)),
        ..message("9", None)
    };
    // Names come from the server, not the interaction's own copy.
    let used = |interaction| {
        found(&discord, server, &answer(interaction))
            .used
            .expect("a line above it")
    };
    let slash = used(Interaction {
        id: "8".into(),
        user_id: "1400000000000000001".into(),
        user: "alice".into(),
        name: Some("config set".into()),
        command_type: Some(CHAT_INPUT),
        ..Default::default()
    });
    assert_eq!(
        (
            slash.user.as_str(),
            slash.name.as_str(),
            slash.slash.as_deref()
        ),
        ("Alice", "/config set", Some("config"))
    );
    assert_eq!(slash.sender, discord::sender_id("1400000000000000001"));
    let user = used(Interaction {
        id: "8".into(),
        user_id: "1400000000000000001".into(),
        user: "alice".into(),
        name: Some("High five".into()),
        command_type: Some(USER_COMMAND),
        target_user: Some(("1400000000000000002".into(), "bob".into())),
        ..Default::default()
    });
    assert_eq!(
        (user.name.as_str(), user.slash, user.target.as_deref()),
        ("High five", None, Some("Bob"))
    );
    // A button's answer, or one that quotes a message, has none.
    let button = answer(Interaction {
        id: "8".into(),
        ..Default::default()
    });
    assert!(found(&discord, server, &button).used.is_none());
    let quoting = Message {
        reply: Some(icebreak_discord_proto::message::Reply::Deleted),
        ..answer(Interaction {
            name: Some("Quote".into()),
            ..Default::default()
        })
    };
    assert!(found(&discord, server, &quoting).used.is_none());
}

/// Scrolled up past what it keeps, a channel that showed its newest
/// messages shows a window of older ones, as Discord's client's does: its
/// newest are kept behind it, following live events, and Jump to present
/// shows. Scrolled down again, they join it.
#[test]
fn earlier_pages_past_what_is_kept_make_a_window() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    let newest = |open: &OpenChannel| -> Vec<u64> {
        open.latest
            .as_ref()
            .map(|latest| latest.messages.keys().copied().collect())
            .unwrap_or_default()
    };
    let total = KEPT_MESSAGES as u64 + 1000;
    open.loaded(Load::Latest, shown(page(total - 50..total)));
    let mut start = total - 50;
    while open.shown.messages.len() < KEPT_MESSAGES {
        start -= 50;
        open.loaded(Load::Earlier, shown(page(start..start + 50)));
    }
    assert!(
        !open.detached(),
        "up to what it keeps, it follows the present"
    );
    assert!(matches!(
        open.history(),
        History::Loaded { present: true, .. }
    ));
    start -= 50;
    open.loaded(Load::Earlier, shown(page(start..start + 50)));
    assert!(open.detached());
    assert!(matches!(
        open.history(),
        History::Loaded { present: false, .. }
    ));
    assert_eq!(
        ids(&open),
        (start..start + KEPT_MESSAGES as u64).collect::<Vec<_>>(),
        "the oldest stay, above what's on screen"
    );
    assert_eq!(
        newest(&open),
        (start + KEPT_MESSAGES as u64..total).collect::<Vec<_>>(),
        "those after it are kept behind it"
    );
    // A new message joins the newest, not the window.
    assert!(!open.live(&Live::Created(message(&total.to_string(), None))));
    assert_eq!(newest(&open).last(), Some(&total));
    // Scrolled down, a page that reaches them shows them with it.
    open.loaded(Load::Later, shown(page(start + 200..start + 250)));
    assert!(!open.detached());
    assert_eq!(ids(&open).last(), Some(&total));
    // Jump to present shows the newest at once.
    open.loaded(Load::Earlier, shown(page(start - 50..start)));
    assert!(open.detached());
    open.present();
    assert!(!open.detached());
    assert_eq!(
        ids(&open),
        (total - KEPT_MESSAGES as u64 + 1..=total).collect::<Vec<_>>(),
        "the newest it keeps, the window's and those behind it together"
    );
}
#[test]
fn typing_expires_at_the_earliest_current_deadline_across_rooms() {
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let first = Instant::now() + TYPING;
    let later = first + TYPING;

    channels.started_typing("one", "alice", "Alice", first, &events);
    assert_eq!(channels.typing_deadline, Some(first));

    channels.started_typing("one", "alice", "Alice", later, &events);
    channels.started_typing("two", "bob", "Bob", first, &events);
    assert_eq!(channels.typing_deadline, Some(first));
    while received.try_recv().is_ok() {}

    channels.expire_typing(first, &events);
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Room(RoomEvent::Typing { room, names })) if room == "two" && names.is_empty()
    ));
    assert!(received.try_recv().is_err());
    assert_eq!(channels.typing_deadline, Some(later));

    channels.expire_typing(later, &events);
    assert!(matches!(
        received.try_recv(),
        Ok(Event::Room(RoomEvent::Typing { room, names })) if room == "one" && names.is_empty()
    ));
    assert_eq!(channels.typing_deadline, None);
}
