use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn sends_edits_and_deletes_messages() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        general,
        ..
    } = Fixture::start("sends_edits_and_deletes_messages").await;
    let mut live = discord.live();
    // Bob chats live until stopped.
    let control = reqwest::Client::new();
    control
        .post(format!("{server}/_control/chat-start"))
        .send()
        .await
        .unwrap();
    let message = live_where(&mut live, |event| match event {
        Live::Created(message) => Some(message),
        _ => None,
    })
    .await;
    control
        .post(format!("{server}/_control/chat-stop"))
        .send()
        .await
        .unwrap();
    assert_eq!(message.author, "Bob");
    assert!(message.content.starts_with("Live Message 0"));
    assert_eq!(
        discord.color(&snapshot.servers[0], &message.author_id),
        Some(0x3498db),
        "Bob's name takes the Mods role's blue"
    );
    snapshot_where(&discord, |snapshot| {
        snapshot.servers[0]
            .text_channels()
            .next()
            .unwrap()
            .marks
            .unread
    })
    .await;

    // Sending, reacting, editing and deleting.
    let nonce = icebreak_discord_proto::message::nonce();
    let sent = discord
        .send(
            &guild,
            &general,
            "hello from Icebreak",
            sending(&nonce, Some(&message.id)),
            vec![],
        )
        .await
        .unwrap();
    assert!(sent.reply.is_some());
    let echoed = live_where(&mut live, |event| match event {
        Live::Created(message) if message.id == sent.id => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(echoed.nonce.as_deref(), Some(nonce.as_str()));
    discord.react(&general, &sent.id, "🎉", true).await.unwrap();
    live_where(&mut live, |event| match event {
        Live::Reaction {
            me: true,
            added: true,
            ..
        } => Some(()),
        _ => None,
    })
    .await;
    let edited = discord.edit(&general, &sent.id, "edited").await.unwrap();
    assert!(edited.edited);
    discord.delete(&general, &sent.id).await.unwrap();
    live_where(&mut live, |event| match event {
        Live::Deleted { id, .. } if id == sent.id => Some(()),
        _ => None,
    })
    .await;
    // Deleting one Discord no longer has, as from a timeline that still
    // showed it, does what was asked.
    discord.delete(&general, &sent.id).await.unwrap();

    // Someone else's message goes only with Manage Messages, which Mods
    // gives.
    post_control(server, "/_control/mention", "");
    let bobs = live_where(&mut live, |event| match event {
        Live::Created(message) if message.content.contains("co-op tonight") => Some(message),
        _ => None,
    })
    .await;
    assert!(discord.delete(&general, &bobs.id).await.is_err());
    let alice = discord.snapshots().borrow().user_id.clone().unwrap();
    let mods = "1400000000000000110";
    for add in [true, false] {
        discord
            .member_role(&guild, &alice, mods, add)
            .await
            .unwrap();
        let snapshot = snapshot_where(&discord, |snapshot| {
            snapshot.servers[0]
                .marks
                .roles
                .iter()
                .any(|role| role == mods)
                == add
        })
        .await;
        let joined = &snapshot.servers[0];
        assert_eq!(
            joined.deletes(&joined.text_channels[0], &alice, &joined.marks.roles),
            if add { Deletes::Any } else { Deletes::Own }
        );
        if add {
            discord.delete(&general, &bobs.id).await.unwrap();
            live_where(&mut live, |event| match event {
                Live::Deleted { id, .. } if id == bobs.id => Some(()),
                _ => None,
            })
            .await;
        }
    }

    // Timed out, Alice only reads "Server" until the timeout ends by
    // itself.
    post_control(server, "/_control/timeout-alice", "2");
    let timed_out = snapshot_where(&discord, |snapshot| {
        snapshot.servers[0].my_timeout.is_some()
    })
    .await;
    let access = |snapshot: &icebreak_discord_api::service::Snapshot| {
        snapshot.servers[0]
            .text_channels()
            .next()
            .unwrap()
            .marks
            .access
    };
    assert_eq!(access(&timed_out), Access::Locked);
    let nonce = icebreak_discord_proto::message::nonce();
    assert!(
        discord
            .send(&guild, &general, "let me in", sending(&nonce, None), vec![])
            .await
            .is_err()
    );
    let lifted = snapshot_where(&discord, |snapshot| {
        snapshot.servers[0].my_timeout.is_none()
    })
    .await;
    assert_eq!(access(&lifted), Access::Join);
    let nonce = icebreak_discord_proto::message::nonce();
    discord
        .send(&guild, &general, "back", sending(&nonce, None), vec![])
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn votes_in_and_posts_polls() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("votes_in_and_posts_polls").await;
    let control = reqwest::Client::new();
    let mut live = discord.live();
    // Polls: a vote comes back live, who voted lists by answer, and Alice's
    // own poll ends early with a notice of its winner.
    let posted = control
        .post(format!("{server}/_control/poll?alice"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let poll = live_where(&mut live, |event| match event {
        Live::Created(message) if message.poll.is_some() => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(poll.id, posted.trim());
    assert!(!poll.editable && !poll.forwardable);
    discord.vote(&general, &poll.id, &[2]).await.unwrap();
    live_where(&mut live, |event| match event {
        Live::Vote {
            answer: 2,
            me: true,
            added: true,
            ..
        } => Some(()),
        _ => None,
    })
    .await;
    let voters = discord
        .voters(&guild, &general, &poll.id, 2, None, 100)
        .await
        .unwrap();
    assert_eq!(voters.len(), 3);
    assert_eq!(voters.iter().filter(|voter| voter.me).count(), 1);
    discord.end_poll(&general, &poll.id).await.unwrap();
    let closed = live_where(&mut live, |event| match event {
        Live::Updated(message) if message.id == poll.id => Some(message),
        _ => None,
    })
    .await;
    assert!(closed.poll.is_some_and(|poll| poll.finalized));
    let notice = live_where(&mut live, |event| match event {
        Live::Created(message) if message.system.is_some() => Some(message),
        _ => None,
    })
    .await;
    assert!(
        notice
            .system
            .as_deref()
            .is_some_and(|said| said.ends_with("Winning answer: 🍜 Ramen, 3 votes (75%).")),
        "{notice:?}"
    );

    // Posting a poll, as Discord's "Create a Poll" dialog does.
    let new_poll = icebreak_discord_api::api::NewPoll {
        question: "Movie tonight?".into(),
        answers: vec![
            icebreak_discord_api::api::NewAnswer {
                text: "Yes".into(),
                emoji: Some("🍿".into()),
            },
            icebreak_discord_api::api::NewAnswer {
                text: "No".into(),
                emoji: None,
            },
        ],
        hours: 4,
        multiselect: false,
    };
    discord
        .send_poll(&guild, &general, &new_poll)
        .await
        .unwrap();
    let posted = live_where(&mut live, |event| match event {
        Live::Created(message) => message
            .poll
            .filter(|poll| poll.question == "Movie tonight?"),
        _ => None,
    })
    .await;
    let answers: Vec<_> = posted
        .answers
        .iter()
        .map(|answer| (answer.id, answer.text.as_str(), answer.emoji.clone()))
        .collect();
    assert_eq!(
        answers,
        [(1, "Yes", Some(("🍿".to_owned(), None))), (2, "No", None)]
    );
    let expiry = posted.expiry.unwrap();
    let now =
        icebreak_discord_proto::message::snowflake_ms(&icebreak_discord_proto::message::nonce());
    assert!(
        expiry.abs_diff(now + 4 * 3_600_000) < 60_000,
        "it takes votes for four hours"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn forwards_messages() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("forwards_messages").await;
    let control = reqwest::Client::new();
    let mut live = discord.live();
    // A message of Bob's to forward.
    post_control(server, "/_control/chat-start", "");
    let message = live_where(&mut live, |event| match event {
        Live::Created(message) => Some(message),
        _ => None,
    })
    .await;
    post_control(server, "/_control/chat-stop", "");
    // Forwarding, as Discord's client does: a message of its own that
    // carries the original, then the message added as another.
    discord
        .forward((&guild, &general, &message.id), (&guild, &general), false)
        .await
        .unwrap();
    let forward = live_where(&mut live, |event| match event {
        Live::Created(forward) if forward.forwarded => Some(forward),
        _ => None,
    })
    .await;
    assert_eq!(forward.content, message.content);
    assert!(!forward.editable && forward.forwardable);
    discord
        .send_forward_note((&guild, &general), "look at this", false)
        .await
        .unwrap();
    live_where(&mut live, |event| match event {
        Live::Created(note) if note.content == "look at this" => Some(()),
        _ => None,
    })
    .await;
    let forwards: serde_json::Value = serde_json::from_str(
        &control
            .get(format!("{server}/_control/forwards"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(forwards[0]["target"], general.as_str());
    // {"location":"forwarding"}
    assert_eq!(
        forwards[0]["context"],
        "eyJsb2NhdGlvbiI6ImZvcndhcmRpbmcifQ=="
    );
    // Forwarded to two places at once, one of which Discord doesn't find the
    // message for at first: both arrive.
    post_control(server, "/_control/forward-misses", "1");
    let (one, two) = tokio::join!(
        discord.forward((&guild, &general, &message.id), (&guild, &general), false),
        discord.forward((&guild, &general, &message.id), (&guild, &general), false),
    );
    one.unwrap();
    two.unwrap();
    // One it goes on not finding fails, and says why.
    post_control(server, "/_control/forward-misses", "9");
    let gone = discord
        .forward((&guild, &general, &message.id), (&guild, &general), false)
        .await
        .unwrap_err();
    assert!(
        gone.to_string().contains("can't find that message"),
        "{gone}"
    );
    post_control(server, "/_control/forward-misses", "0");
    // A message Discord doesn't have isn't forwarded.
    assert!(
        discord
            .forward((&guild, &general, "1"), (&guild, &general), false)
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn types_and_mentions() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("types_and_mentions").await;
    let control = reqwest::Client::new();
    let mut live = discord.live();
    // Bob starts typing, and Icebreak says Alice is typing.
    control
        .post(format!("{server}/_control/typing"))
        .send()
        .await
        .unwrap();
    let typing = live_where(&mut live, |event| match event {
        Live::Typing {
            guild,
            channel,
            name,
            ..
        } => Some((guild, channel, name)),
        _ => None,
    })
    .await;
    assert_eq!(
        typing,
        (Some(guild.clone()), general.clone(), "Bob".to_owned())
    );
    discord.typing(&general).await.unwrap();
    let typed = control
        .get(format!("{server}/_control/typed"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let typed: Vec<String> = serde_json::from_str(&typed).unwrap();
    assert_eq!(typed, vec![general.clone()]);

    // Mentions: a search finds members by name, and only Mods may be mentioned,
    // since Alice can't mention everyone.
    let found = discord.search_members(&guild, "car").await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(discord.name(&guild, &found[0]).as_deref(), Some("Carol"));
    let listed = discord.snapshots().borrow().servers[0].clone();
    assert!(
        !listed
            .text_channels()
            .next()
            .unwrap()
            .marks
            .mention_everyone
    );
    let mentionable: Vec<_> = listed
        .mentionable(false)
        .into_iter()
        .map(|(_, name, _)| name)
        .collect();
    assert_eq!(mentionable, ["Mods"]);
    assert_eq!(
        listed.mentionable(true).len(),
        5,
        "Bots, Crew, Staff and Leads too, for those who may"
    );
}
