use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn makes_group_dms_and_answers_requests() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        ..
    } = Fixture::start("makes_group_dms_and_answers_requests").await;
    let dm = |name: &str| {
        snapshot
            .conversations
            .iter()
            .find(|dm| dm.name == name)
            .unwrap()
            .id
            .clone()
    };
    let (erin, frank) = (dm("Erin"), dm("Free Nitro"));
    let carol_id = discord.find_people("carol")[0].id.clone();
    // Friends added to a DM make a group of them; more join it later.
    let dave = discord.find_people("da")[0].id.clone();
    let group = discord
        .create_group(&[carol_id.clone(), dave.clone()])
        .await
        .unwrap();
    let people_in = |snapshot: &Snapshot| {
        snapshot
            .conversations
            .iter()
            .find(|conversation| conversation.id == group && conversation.group)
            .map(|conversation| conversation.people)
    };
    snapshot_where(&discord, |snapshot| people_in(snapshot) == Some(3)).await;
    let bob_id = discord.find_people("bob")[0].id.clone();
    discord.add_to_group(&group, &[bob_id]).await.unwrap();
    snapshot_where(&discord, |snapshot| people_in(snapshot) == Some(4)).await;
    // Leaving it without telling the others, as its dialog's box does.
    discord.leave_group(&group, true).await.unwrap();
    snapshot_where(&discord, |snapshot| people_in(snapshot).is_none()).await;
    assert_eq!(
        super::control(server, "GET", "/_control/group-leaves", ""),
        format!(r#"[{{"channel":"{group}","silent":"true"}}]"#)
    );

    // Each request shows its latest message, as Discord's requests list
    // loads it, and stops once it's answered.
    snapshot_where(&discord, |snapshot| {
        snapshot.conversations.iter().any(|dm| {
            dm.id == erin
                && dm.preview.as_ref().is_some_and(|preview| {
                    preview.text.starts_with("Hi Alice, Bob gave me your name")
                })
        })
    })
    .await;
    // A request can be read before answering it. Accepting Erin's makes it
    // a DM; ignoring the spam removes it.
    let asked = discord
        .history(PRIVATE, &erin, Span::Latest)
        .await
        .unwrap()
        .messages;
    assert!(
        asked[0]
            .content
            .starts_with("Hi Alice, Bob gave me your name")
    );
    discord.answer_request(&erin, true).await.unwrap();
    discord.answer_request(&frank, false).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|dm| dm.id == erin && !dm.request && dm.mentions == 1 && dm.preview.is_none())
            && !snapshot.conversations.iter().any(|dm| dm.id == frank)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn rings_and_befriends() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("rings_and_befriends").await;
    // Dave isn't a friend, and Discord doesn't let Alice ring him.
    post_control(server, "/_control/dm", "");
    let dave = snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|found| found.name == "Dave")
    })
    .await
    .conversations
    .iter()
    .find(|found| found.name == "Dave")
    .cloned()
    .unwrap();
    let (dave, dave_user) = (dave.id.clone(), dave.person.clone().unwrap());
    let assigned = discord.join(PRIVATE, &dave).await.unwrap();
    let mut call = timeout(
        WAIT,
        Call::connect(&assigned, PRIVATE, &dave, std::sync::Arc::new(Quiet)),
    )
    .await
    .expect("timed out connecting to the DM call")
    .unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|found| found.id == dave && found.call)
    })
    .await;
    assert!(!discord.ring(&dave).await.unwrap(), "Dave can't be rung");

    // Alice sends Dave a friend request, which he accepts; then he can be rung.
    discord.befriend(&dave_user).await.unwrap();
    let requested = |snapshot: &Snapshot| -> Vec<(String, bool)> {
        snapshot
            .friend_requests
            .iter()
            .map(|request| (request.name.clone(), request.incoming))
            .collect()
    };
    snapshot_where(&discord, |snapshot| {
        requested(snapshot) == [("Erin".to_owned(), true), ("Dave".to_owned(), false)]
    })
    .await;
    snapshot_where(&discord, |snapshot| snapshot.friends.contains(&dave_user)).await;
    assert!(discord.ring(&dave).await.unwrap(), "Dave is a friend now");
    call.leave();
    discord.leave(PRIVATE);
    snapshot_where(&discord, |snapshot| !snapshot.voice.contains_key(&dave)).await;

    // Erin's friend request is ignored.
    let erin = discord.snapshots().borrow().friend_requests[0]
        .user_id
        .clone();
    discord.remove_friend_request(&erin).await.unwrap();
    snapshot_where(&discord, |snapshot| snapshot.friend_requests.is_empty()).await;

    // Friend requests by username: to someone unknown, to Frank, who takes
    // none, and to Erin.
    let refused = |name: &'static str| {
        let discord = &discord;
        async move {
            discord
                .add_friend_by_username(name)
                .await
                .expect_err("refused")
                .to_string()
        }
    };
    assert_eq!(
        refused("nobody").await,
        "Discord has nobody by that username."
    );
    assert_eq!(
        refused("frank_deals").await,
        "They don't take friend requests from people they don't know."
    );
    assert_eq!(refused("bob").await, "You're already friends.");
    discord.add_friend_by_username("erin").await.unwrap();
    snapshot_where(&discord, |snapshot| {
        requested(snapshot) == [("Erin".to_owned(), false)]
    })
    .await;
}

/// Erin shares no friend and no small server with Alice, so Discord counts her
/// request a stranger's and accepts it only once the client confirms it. The
/// fake refuses one without the confirmation, as Discord answers 80013.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn accepts_a_strangers_friend_request() {
    let Fixture { _fake, discord, .. } = Fixture::start("accepts_a_strangers_friend_request").await;
    let erin = snapshot_where(&discord, |snapshot| !snapshot.friend_requests.is_empty())
        .await
        .friend_requests[0]
        .clone();
    assert!(erin.name == "Erin" && erin.incoming, "{erin:?}");
    discord.befriend(&erin.user_id).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot.friends.contains(&erin.user_id)
    })
    .await;
    snapshot_where(&discord, |snapshot| snapshot.friend_requests.is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn acts_from_a_dms_menu() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("acts_from_a_dms_menu").await;
    // Dave writes, and Alice and he become friends.
    post_control(server, "/_control/dm", "");
    let dave = snapshot_where(&discord, |snapshot| {
        snapshot
            .conversations
            .iter()
            .any(|found| found.name == "Dave")
    })
    .await
    .conversations
    .iter()
    .find(|found| found.name == "Dave")
    .cloned()
    .unwrap();
    let (dave, dave_user) = (dave.id.clone(), dave.person.clone().unwrap());
    discord.befriend(&dave_user).await.unwrap();
    snapshot_where(&discord, |snapshot| snapshot.friends.contains(&dave_user)).await;
    // From Dave's DM's menu: a nickname for him and a note on him, ignoring
    // and muting, then unfriending, blocking and unblocking, and closing it.
    let dave_dm = |snapshot: &Snapshot| {
        snapshot
            .conversations
            .iter()
            .find(|found| found.id == dave)
            .cloned()
    };
    discord
        .set_friend_nickname(&dave_user, "Davey")
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        dave_dm(snapshot).is_some_and(|dm| dm.name == "Davey")
            && snapshot
                .friend_list
                .iter()
                .any(|friend| friend.name == "Davey" && friend.nickname.as_deref() == Some("Davey"))
    })
    .await;
    assert_eq!(discord.note(&dave_user).await.unwrap(), "", "no note yet");
    discord
        .set_note(&dave_user, "Met at the jam")
        .await
        .unwrap();
    assert_eq!(discord.note(&dave_user).await.unwrap(), "Met at the jam");
    // Discord is asked once; another client's change comes by the gateway.
    let note_reads = || control(server, "GET", "/_control/note-reads", "");
    assert_eq!(note_reads(), "1");
    post_control(
        server,
        &format!("/_control/note-elsewhere?user={dave_user}&note=Owes+me"),
        "",
    );
    timeout(WAIT, async {
        while discord.note(&dave_user).await.unwrap() != "Owes me" {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(note_reads(), "1");
    discord.ignore(&dave_user, true).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        *snapshot.ignored == [dave_user.clone()]
    })
    .await;
    discord.ignore(&dave_user, false).await.unwrap();
    snapshot_where(&discord, |snapshot| snapshot.ignored.is_empty()).await;
    discord
        .mute_private(&dave, true, Some(15 * 60))
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        dave_dm(snapshot).is_some_and(|dm| dm.muted)
    })
    .await;
    discord.mute_private(&dave, false, None).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        dave_dm(snapshot).is_some_and(|dm| !dm.muted)
    })
    .await;
    discord.mute_private(&dave, true, None).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        dave_dm(snapshot).is_some_and(|dm| dm.muted)
    })
    .await;

    discord.unfriend(&dave_user, "ContextMenu").await.unwrap();
    snapshot_where(&discord, |snapshot| {
        !snapshot.friends.contains(&dave_user)
            && dave_dm(snapshot).is_some_and(|dm| dm.name == "Dave")
    })
    .await;
    discord
        .block(&dave_user, true, "ContextMenu")
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot.blocked.contains(&dave_user)
            && snapshot
                .blocked_list
                .iter()
                .any(|blocked| blocked.user_id == dave_user && blocked.name == "Dave")
    })
    .await;
    discord
        .block(&dave_user, false, "ContextMenu")
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        !snapshot.blocked.contains(&dave_user) && snapshot.blocked_list.is_empty()
    })
    .await;
    // Each says where in Discord's client it came from: the request from
    // a profile, the rest from the DM's menu.
    assert_eq!(
        super::control(server, "GET", "/_control/relationship-changes", ""),
        format!(
            r#"[{{"method":"PUT","user":"{dave_user}","type":null,"location":"User Profile"}},{{"method":"DELETE","user":"{dave_user}","type":null,"location":"ContextMenu"}},{{"method":"PUT","user":"{dave_user}","type":2,"location":"ContextMenu"}},{{"method":"DELETE","user":"{dave_user}","type":null,"location":"ContextMenu"}}]"#
        )
    );
    discord.close_dm(&dave).await.unwrap();
    snapshot_where(&discord, |snapshot| dave_dm(snapshot).is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn peeks_at_a_channel_without_reading_it() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        general,
        ..
    } = Fixture::start("peeks_at_a_channel_without_reading_it").await;
    let bob = snapshot
        .conversations
        .iter()
        .find(|dm| dm.name == "Bob")
        .unwrap()
        .clone();
    assert!(bob.unread && bob.mentions == 2);
    let acks = || {
        serde_json::from_str::<Vec<Vec<String>>>(&control(server, "GET", "/_control/acks", ""))
            .unwrap()
    };
    let before = acks();
    control(server, "POST", "/_control/history", "");

    // Bob's unread DM: its newest messages, oldest first, asked for once and
    // only as many as are shown.
    let said: Vec<_> = discord
        .peek(PRIVATE, &bob.id, 6)
        .await
        .unwrap()
        .into_iter()
        .map(|message| message.content)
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
    let general_said = discord.peek(&guild, &general, 2).await.unwrap();
    assert_eq!(general_said.len(), 2);
    assert!(general_said[0].order() < general_said[1].order());
    let asked: Vec<String> =
        serde_json::from_str(&control(server, "GET", "/_control/history", "")).unwrap();
    assert_eq!(asked, ["?limit=6", "?limit=2"]);

    // Nothing is read: no acknowledgement goes, even after reads' batch, and
    // the DM stays unread with its mentions.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(acks(), before);
    let now = discord.snapshots().borrow().clone();
    let still = now.conversations.iter().find(|dm| dm.id == bob.id).unwrap();
    assert!(still.unread && still.mentions == 2);
}
