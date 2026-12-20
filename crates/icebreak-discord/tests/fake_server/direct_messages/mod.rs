//! Direct messages, groups and friends.

use super::*;

mod makes_group_dms_and;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn lists_dms_and_notifies() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        general,
        ..
    } = Fixture::start("lists_dms_and_notifies").await;
    let control = reqwest::Client::new();
    let mut live = discord.live();
    // DMs and message requests, the latest first; each unread message in a
    // DM counts as a mention, and requests count none.
    let listed: Vec<_> = snapshot
        .conversations
        .iter()
        .map(|dm| {
            (
                dm.name.as_str(),
                dm.request,
                dm.spam,
                dm.unread,
                dm.mentions,
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Erin", true, false, true, 0),
            ("Free Nitro", true, true, false, 0),
            ("Bob", false, false, true, 2),
            ("Weekend plans", false, false, false, 0)
        ]
    );
    let id = |name: &str| {
        snapshot
            .conversations
            .iter()
            .find(|dm| dm.name == name)
            .unwrap()
            .id
            .clone()
    };
    let (dm_bob, weekend) = (id("Bob"), id("Weekend plans"));
    assert!(
        snapshot.conversations[2]
            .avatar
            .as_deref()
            .is_some_and(|avatar| avatar.contains("/avatars/1400000000000000002/bob1.png"))
    );
    let history = discord
        .history(PRIVATE, &dm_bob, Span::Latest)
        .await
        .unwrap()
        .messages;
    let said: Vec<_> = history
        .iter()
        .map(|message| message.content.as_str())
        .collect();
    assert_eq!(
        said,
        [
            "Did you see the trip notes?",
            "Yes, bringing snacks",
            "Great",
            "See you at nine"
        ]
    );
    discord.mark_read(PRIVATE, &dm_bob, true);
    snapshot_where(&discord, |snapshot| {
        let bob = snapshot.conversations.iter().find(|dm| dm.id == dm_bob);
        bob.is_some_and(|bob| !bob.unread && bob.mentions == 0)
    })
    .await;
    let nonce = icebreak_discord_proto::message::nonce();
    let sent = discord
        .send(
            PRIVATE,
            &dm_bob,
            "On my way",
            sending(&nonce, Some(&history[3].id)),
            // A message carries several files.
            vec![
                ("map.txt".into(), b"left at the lake".to_vec()),
                ("list.txt".into(), b"snacks".to_vec()),
            ],
        )
        .await
        .unwrap();
    assert!(sent.reply.is_some());
    let names: Vec<_> = sent
        .attachments
        .iter()
        .map(|file| file.name.as_str())
        .collect();
    assert_eq!(names, ["map.txt", "list.txt"]);
    live_where(&mut live, |event| match event {
        Live::Created(message) if message.id == sent.id => Some(()),
        _ => None,
    })
    .await;

    // A group DM lists everyone in it, with friends' presence.
    discord.view(PRIVATE, Some(&weekend));
    let members = live_where(&mut live, |event| match event {
        Live::Members {
            channel, members, ..
        } if channel == weekend => Some(members),
        _ => None,
    })
    .await;
    let listed: Vec<_> = members
        .iter()
        .map(|member| (member.name.as_str(), member.group.as_str(), member.presence))
        .collect();
    assert_eq!(
        listed,
        [
            ("Alice", "Members — 3", Presence::Online),
            ("Bob", "Members — 3", Presence::DoNotDisturb),
            ("Carol", "Members — 3", Presence::Idle)
        ]
    );

    // Dave writes for the first time: his new DM comes first, unread.
    control
        .post(format!("{server}/_control/dm"))
        .send()
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot.conversations.len() == 5
            && snapshot.conversations[0].name == "Dave"
            && snapshot.conversations[0].mentions == 1
    })
    .await;
    // His message notifies, as DMs do.
    let notified = live_where(&mut live, |event| match event {
        Live::Notify { guild, message } => Some((guild, message.author)),
        _ => None,
    })
    .await;
    assert_eq!(notified, (None, "Dave".to_owned()));
    // The server notifies for mentions only: Bob's photos don't, his mention does.
    for control_path in ["gallery", "mention"] {
        control
            .post(format!("{server}/_control/{control_path}"))
            .send()
            .await
            .unwrap();
    }
    let notified = live_where(&mut live, |event| match event {
        Live::Notify { guild, message } => Some((guild, message.content)),
        _ => None,
    })
    .await;
    assert_eq!(notified.0.as_deref(), Some(guild.as_str()));
    assert!(
        notified.1.ends_with("are you in for co-op tonight?"),
        "{}",
        notified.1
    );

    // Reading #general and Dave's DM together, as marking a server read
    // does, acknowledges both in one request.
    let dm_dave = discord.snapshots().borrow().conversations[0].id.clone();
    let before = serde_json::from_str::<Vec<Vec<String>>>(&self::control(
        server,
        "GET",
        "/_control/acks",
        "",
    ))
    .unwrap()
    .len();
    discord.mark_read(&guild, &general, true);
    discord.mark_read(PRIVATE, &dm_dave, true);
    // Reads from just before, such as Bob's DM, may go in the same request.
    let both = |request: &Vec<String>| request.contains(&general) && request.contains(&dm_dave);
    timeout(WAIT, async {
        loop {
            let acks: Vec<Vec<String>> =
                serde_json::from_str(&self::control(server, "GET", "/_control/acks", "")).unwrap();
            if acks[before..].iter().any(both) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("both reads are acknowledged in one request");

    // Mark Unread on Dave's message reads up to just before it, as a manual
    // acknowledgement with the one mention after it, and his DM is unread
    // again, as the MESSAGE_ACK that comes back says too.
    let read = snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|dm| dm.id == dm_dave && !dm.unread && dm.last_read > 0)
    })
    .await;
    let newest = read
        .conversations
        .iter()
        .find(|dm| dm.id == dm_dave)
        .unwrap()
        .last_read;
    let before = newest - (1 << 22);
    discord.mark_unread(&dm_dave, before, 1, true);
    let manual = timeout(WAIT, async {
        loop {
            let acks: Vec<serde_json::Value> =
                serde_json::from_str(&self::control(server, "GET", "/_control/manual-acks", ""))
                    .unwrap();
            if let Some(ack) = acks.into_iter().next() {
                break ack;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("Mark Unread is acknowledged");
    assert_eq!(
        manual,
        serde_json::json!({"channel_id": dm_dave, "message_id": before.to_string(), "mention_count": 1})
    );
    snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|dm| dm.id == dm_dave && dm.unread && dm.mentions == 1 && dm.last_read == before)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn opens_dms_and_searches_pins() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        general,
        bob,
        ..
    } = Fixture::start("opens_dms_and_searches_pins").await;
    let mut live = discord.live();
    let dm = |name: &str| {
        snapshot
            .conversations
            .iter()
            .find(|dm| dm.name == name)
            .unwrap()
            .id
            .clone()
    };
    let dm_bob = dm("Bob");
    // New DMs: friends come first, others by name, and opening a DM with
    // Carol starts one, which the DM list gains; opening it again finds it.
    let friends: Vec<_> = discord
        .find_people("")
        .into_iter()
        .map(|person| (person.name, person.friend))
        .collect();
    assert_eq!(
        friends,
        [("Bob".to_owned(), true), ("Carol".to_owned(), true)]
    );
    let found = discord.find_people("da");
    assert_eq!(found[0].name, "Dave");
    assert!(!found[0].friend);
    let carol_id = discord.find_people("carol")[0].id.clone();
    let carol_dm = discord.open_dm(&carol_id).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|conversation| conversation.id == carol_dm)
    })
    .await;
    assert_eq!(discord.open_dm(&carol_id).await.unwrap(), carol_dm);

    // A DM's pins, and a search of it, which waits while Discord indexes
    // the DM, newest first, and asks again as Discord's client does.
    let pinned: Vec<_> = discord.pins(PRIVATE, &dm_bob).await.unwrap();
    assert_eq!(pinned.len(), 1);
    assert_eq!(pinned[0].content, "Did you see the trip notes?");
    let waits = std::sync::atomic::AtomicUsize::new(0);
    let waited = || {
        waits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    };
    let search = |guild: String, channel: Option<String>, text: &'static str, sort| {
        let discord = discord.clone();
        async move {
            let channel = channel.as_deref();
            match discord.search(&guild, channel, text, sort, 0, &|| {}).await {
                Ok(Searched::Found(found)) => found,
                other => panic!("{other:?}"),
            }
        }
    };
    let found = match discord
        .search(PRIVATE, Some(&dm_bob), "SEE", Sort::Newest, 0, &waited)
        .await
        .unwrap()
    {
        Searched::Found(found) => found,
        Searched::Indexing => panic!("still indexing"),
    };
    let said: Vec<_> = found
        .messages
        .iter()
        .map(|message| message.content.as_str())
        .collect();
    assert_eq!(said, ["See you at nine", "Did you see the trip notes?"]);
    assert_eq!(found.total, 2);
    assert_eq!(waits.into_inner(), 1);
    let oldest = search(
        PRIVATE.to_owned(),
        Some(dm_bob.clone()),
        "see",
        Sort::Oldest,
    )
    .await;
    assert_eq!(oldest.messages[0].content, "Did you see the trip notes?");
    // From Bob by username, with a key and its answer apart; someone
    // nobody knows is words.
    let from_bob = search(
        PRIVATE.to_owned(),
        Some(dm_bob.clone()),
        "from: bob",
        Sort::Newest,
    )
    .await;
    assert!(
        from_bob
            .messages
            .iter()
            .all(|message| message.author_id == bob)
    );
    assert_eq!(from_bob.total, 3);
    let asked: Vec<String> =
        serde_json::from_str(&self::control(server, "GET", "/_control/searches", "")).unwrap();
    assert_eq!(
        asked,
        [
            "content=SEE&sort_by=timestamp&sort_order=desc&offset=0",
            "content=SEE&sort_by=timestamp&sort_order=desc&offset=0&attempts=1",
            "content=see&sort_by=timestamp&sort_order=asc&offset=0",
            format!("author_id={bob}&sort_by=timestamp&sort_order=desc&offset=0").as_str(),
        ]
    );

    // A server channel's pins, and a search of its server, here narrowed to
    // the channel with in:, which Discord indexes the same way.
    let pinned = discord.pins(&guild, &general).await.unwrap();
    assert_eq!(pinned.len(), 1);
    assert!(pinned[0].content.starts_with("Welcome to **Icebreak**"));
    // Bob's picture after it, pinned as Alice's Crew role allows: Discord
    // says it's pinned, and it leads the pins until it's unpinned.
    let after = discord
        .history(&guild, &general, Span::After(&pinned[0].id))
        .await
        .unwrap()
        .messages;
    let sunset = after
        .iter()
        .find(|message| {
            message
                .attachments
                .iter()
                .any(|attachment| attachment.image)
        })
        .expect("Bob's picture follows the welcome");
    assert!(pinned[0].pinned && !sunset.pinned);
    discord.pin(&general, &sunset.id, true).await.unwrap();
    let updated = live_where(&mut live, |event| match event {
        Live::Updated(message) if message.id == sunset.id => Some(message),
        _ => None,
    })
    .await;
    assert!(updated.pinned);
    let pins = discord.pins(&guild, &general).await.unwrap();
    assert_eq!(pins.len(), 2);
    assert_eq!(pins[0].id, sunset.id);
    assert!(pins[0].attachments[0].preview_url.is_some());
    discord.pin(&general, &sunset.id, false).await.unwrap();
    assert_eq!(discord.pins(&guild, &general).await.unwrap().len(), 1);
    let found = search(guild.clone(), None, "welcome in:general", Sort::Newest).await;
    let said: Vec<_> = found
        .messages
        .iter()
        .map(|message| message.content.as_str())
        .collect();
    assert_eq!(said.len(), 2);
    assert_eq!(said[0], "The welcome has the plan");
    assert!(said[1].starts_with("Welcome to **Icebreak**"));
    assert_eq!(discord.name(&guild, &bob).as_deref(), Some("Bob"));
}
