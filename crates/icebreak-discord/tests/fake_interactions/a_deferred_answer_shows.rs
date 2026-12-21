use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_deferred_answer_shows_thinking_then_its_content() {
    let fixture = Fixture::start("a_deferred_answer_shows_thinking_then_its_content").await;
    let mut live = fixture.discord.live();
    let options = json!([
        {"type": 3, "name": "text", "value": "hi"},
        {"type": 4, "name": "times", "value": 2},
    ]);
    let run = fixture.run("6000", "echo", options);
    assert!(fixture.discord.run_command(run, vec![]).await.unwrap());
    let thinking = live_where(&mut live, |live| match live {
        // The components control may still be posting Status Bot's other
        // messages, so this waits for the one still loading.
        Live::Created(message)
            if message.author_id == fixture.deploy.author_id && message.flags & (1 << 7) != 0 =>
        {
            Some(message)
        }
        _ => None,
    })
    .await;
    assert_eq!(thinking.content, "");
    assert_eq!(thinking.flags & (1 << 7), 1 << 7);
    let answered = live_where(&mut live, |live| match live {
        Live::Updated(message) if message.id == thinking.id => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(answered.content, "hi hi");
    assert_eq!(answered.flags & (1 << 7), 0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn autocomplete_keeps_only_the_newest_answer() {
    let fixture = Arc::new(Fixture::start("autocomplete_keeps_only_the_newest_answer").await);
    let typed = |nonce: &str, value: &str| {
        fixture.run(
            nonce,
            "find",
            json!([{"type": 3, "name": "query", "value": value, "focused": true}]),
        )
    };
    // The first key asks at once, as Discord's client's debounce does.
    let choices = fixture
        .discord
        .autocomplete(typed("7000", "s"))
        .await
        .unwrap()
        .expect("the first keystroke is answered");
    assert_eq!(choices.as_array().map(Vec::len), Some(3));
    assert_eq!(fixture.sent().len(), 1);
    // Keys pressed soon after it wait for typing to pause: only the last
    // is sent.
    let second = {
        let (fixture, run) = (fixture.clone(), typed("7001", "st"));
        tokio::spawn(async move { fixture.discord.autocomplete(run).await })
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(fixture.sent().len(), 1, "waiting for typing to pause");
    let choices = fixture
        .discord
        .autocomplete(typed("7002", "sta"))
        .await
        .unwrap()
        .expect("the newest autocomplete is answered");
    assert_eq!(
        choices,
        json!([{"name": "staging", "value": "staging"}, {"name": "status", "value": "status"}])
    );
    assert_eq!(second.await.unwrap().unwrap(), None);
    let sent = fixture.sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1]["type"], 4);
    assert_eq!(sent[1]["nonce"], "7002");
    assert!(sent[1].get("analytics_location").is_none());
    assert_eq!(sent[1]["data"]["options"][0]["focused"], true);
    // Once that went, the next key asks at once again.

    // One sent but answered after a newer one started is dropped.
    let slow = {
        let (fixture, run) = (fixture.clone(), typed("7003", "sl"));
        tokio::spawn(async move { fixture.discord.autocomplete(run).await })
    };
    timeout(WAIT, async {
        while fixture.sent().len() < 3 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let newest = fixture
        .discord
        .autocomplete(typed("7004", "p"))
        .await
        .unwrap();
    assert_eq!(
        newest,
        Some(json!([{"name": "production", "value": "production"}]))
    );
    assert_eq!(slow.await.unwrap().unwrap(), None);
    assert_eq!(fixture.sent().len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn an_attachment_option_is_uploaded_first() {
    let fixture = Fixture::start("an_attachment_option_is_uploaded_first").await;
    let mut live = fixture.discord.live();
    let mut run = fixture.run(
        "8000",
        "upload",
        json!([{"type": 11, "name": "file", "value": 0}]),
    );
    run.files = vec!["a.png".into()];
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), [7; 300]).unwrap();
    assert!(
        fixture
            .discord
            .run_command(run, vec![file.path().to_owned()])
            .await
            .unwrap()
    );
    let sent = fixture.sent();
    assert_eq!(sent.len(), 1);
    // As Discord's client: uploaded, then named by where it went.
    let attachment = &sent[0]["data"]["attachments"][0];
    assert_eq!(attachment["id"], "0");
    assert_eq!(attachment["filename"], "a.png");
    assert!(
        attachment["uploaded_filename"]
            .as_str()
            .is_some_and(|name| name.starts_with("uploads/"))
    );
    assert_eq!(
        sent[0]["files"],
        json!([{"index": "0", "name": "a.png", "size": 300}])
    );
    // Waits for the answer itself: the components control may still be
    // posting Status Bot's other messages.
    let answer = live_where(&mut live, |live| match live {
        Live::Created(message) if message.content.starts_with("Got") => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(answer.content, "Got a.png (300 bytes)");

    // A file named but not sent never goes.
    let mut lost = fixture.run(
        "8001",
        "upload",
        json!([{"type": 11, "name": "file", "value": 0}]),
    );
    lost.files = vec!["b.png".into()];
    assert!(fixture.discord.run_command(lost, vec![]).await.is_err());
    assert_eq!(fixture.sent().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn an_ephemeral_answer_never_comes_back_after_a_reconnect_or_history() {
    let fixture =
        Fixture::start("an_ephemeral_answer_never_comes_back_after_a_reconnect_or_history").await;
    let (discord, guild) = (&fixture.discord, fixture.guild.as_str());
    let channel = fixture.deploy.channel_id.as_str();
    let marks = |snapshot: &Snapshot| {
        snapshot.servers[0]
            .text_channels()
            .find(|shown| shown.channel.id == channel)
            .unwrap()
            .marks
    };
    discord.mark_read(guild, channel, true);
    snapshot_where(discord, |snapshot| !marks(snapshot).unread).await;
    let mut live = discord.live();
    assert!(
        discord
            .interact(&fixture.click("5000", 2, "form"))
            .await
            .unwrap()
    );
    let form = live_where(&mut live, |live| match live {
        Live::InteractionModal(form) if form["nonce"] == "5000" => Some(form),
        _ => None,
    })
    .await;
    let submit = Interaction::Modal {
        nonce: "5001".into(),
        guild: Some(fixture.guild.clone()),
        channel: channel.into(),
        application: form["application"]["id"].as_str().unwrap().into(),
        id: form["id"].as_str().unwrap().into(),
        custom_id: form["custom_id"].as_str().unwrap().into(),
        components: json!([
            {"type": 18, "component": {"type": 4, "custom_id": "summary", "value": "Quiet"}},
            {"type": 18, "component": {"type": 3, "custom_id": "environment", "values": ["staging"]}},
        ]),
        files: Vec::new(),
    };
    assert!(discord.interact(&submit).await.unwrap());
    // Discord sends it without its server, to Alice alone.
    let reply = live_where(&mut live, |live| match live {
        Live::Created(message) if message.content.starts_with("Noted") => Some(message),
        _ => None,
    })
    .await;
    assert!(reply.ephemeral && !reply.loading);
    assert_eq!(reply.channel_id, channel);
    // It's placed in its server's channel, not taken for a DM's message,
    // and isn't unread there: the channel's history doesn't have it.
    assert!(
        discord
            .interact(&fixture.click("5002", 2, "ok"))
            .await
            .unwrap()
    );
    live_where(&mut live, |live| match live {
        Live::Updated(message) if message.id == fixture.deploy.id => Some(()),
        _ => None,
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let shown = marks(&discord.snapshots().borrow());
    assert!(!shown.unread && shown.mentions == 0, "{shown:?}");
    let in_history = |page: icebreak_discord_proto::message::Page| {
        page.messages.iter().any(|message| message.id == reply.id)
    };
    let latest = discord
        .history(guild, channel, icebreak_discord_api::api::Span::Latest)
        .await
        .unwrap();
    assert!(!in_history(latest));

    // Nor does a resumed session bring it back.
    control(fixture.server, "POST", "/_control/gateway-reconnect", "");
    timeout(WAIT, async {
        while !control(fixture.server, "GET", "/_control/sessions", "").contains("\"resumes\":1") {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the session didn't resume");
    assert!(
        discord
            .interact(&fixture.click("5003", 2, "ok"))
            .await
            .unwrap()
    );
    live_where(&mut live, |live| match live {
        Live::Created(message) if message.id == reply.id => {
            panic!("the ephemeral answer came again")
        }
        Live::Updated(message) if message.id == fixture.deploy.id => Some(()),
        _ => None,
    })
    .await;
    let latest = discord
        .history(guild, channel, icebreak_discord_api::api::Span::Latest)
        .await
        .unwrap();
    assert!(!in_history(latest));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn context_menu_commands_run_on_their_message_or_person() {
    let fixture = Fixture::start("context_menu_commands_run_on_their_message_or_person").await;
    let mut live = fixture.discord.live();
    let alice = fixture
        .discord
        .snapshots()
        .borrow()
        .user_id
        .clone()
        .unwrap();
    // As the index lists them: a message command and a user command.
    let menu_command = |id: &str, kind: u64, name: &str| {
        Arc::new(json!({
            "id": id, "application_id": "1400000000000000007", "version": "1400000000000000720",
            "type": kind, "name": name, "description": "",
        }))
    };
    let run = |nonce: &str, command: Arc<Value>, target: &str| interactions::CommandUse {
        target: Some(target.into()),
        command,
        options: json!([]),
        ..fixture.run(nonce, "", json!([]))
    };
    let quote = run(
        "7000",
        menu_command("1400000000000000707", 3, "Quote"),
        &fixture.deploy.id,
    );
    assert!(fixture.discord.run_command(quote, vec![]).await.unwrap());
    let sent = fixture.sent();
    let body = &sent[0];
    assert_eq!(body["type"], 2);
    assert_eq!(body["data"]["type"], 3);
    assert_eq!(body["data"]["name"], "Quote");
    assert_eq!(body["data"]["target_id"], fixture.deploy.id.as_str());
    // Empty options, and the chat bar's analytics_location, as Discord's
    // client sends a context menu's command.
    assert_eq!(body["data"]["options"], json!([]));
    assert_eq!(body["analytics_location"], "slash_ui");
    let created = live_where(&mut live, |live| match live {
        Live::InteractionCreated { nonce, id } if nonce == "7000" => Some(id),
        _ => None,
    })
    .await;
    let quoted = live_where(&mut live, |live| match live {
        // A command's answer, not one of the components control's posts.
        Live::Created(message)
            if message.author_id == fixture.deploy.author_id && message.interaction.is_some() =>
        {
            Some(message)
        }
        _ => None,
    })
    .await;
    let used = quoted.interaction.clone().unwrap();
    assert_eq!(used.id, created);
    assert_eq!(used.command_type, Some(message::MESSAGE_COMMAND));
    assert_eq!(
        used.target_message_id.as_deref(),
        Some(fixture.deploy.id.as_str())
    );
    assert!(quoted.content.starts_with("> Deploy"), "{}", quoted.content);
    // A type 23 answer replies to the message it ran on.
    match &quoted.reply {
        Some(Reply::Message { id, .. }) => assert_eq!(id, &fixture.deploy.id),
        other => panic!("not a reply to the deploy message: {other:?}"),
    }

    let wave = run(
        "7001",
        menu_command("1400000000000000708", 2, "Wave"),
        &alice,
    );
    assert!(fixture.discord.run_command(wave, vec![]).await.unwrap());
    assert_eq!(fixture.sent()[1]["data"]["target_id"], alice.as_str());
    let waved = live_where(&mut live, |live| match live {
        // A command's answer, not one of the components control's posts.
        Live::Created(message)
            if message.author_id == fixture.deploy.author_id && message.interaction.is_some() =>
        {
            Some(message)
        }
        _ => None,
    })
    .await;
    assert_eq!(waved.content, format!("👋 <@{alice}>"));
    assert!(waved.reply.is_none());
    let used = waved.interaction.clone().unwrap();
    assert_eq!(used.command_type, Some(message::USER_COMMAND));
    assert_eq!(
        used.target_user.map(|(id, _)| id).as_deref(),
        Some(alice.as_str())
    );

    // One without a target fails, as Discord refuses it.
    let lost = interactions::CommandUse {
        target: None,
        ..run(
            "7002",
            menu_command("1400000000000000708", 2, "Wave"),
            &alice,
        )
    };
    assert!(fixture.discord.run_command(lost, vec![]).await.unwrap());
    live_where(&mut live, |live| match live {
        Live::InteractionFailure { nonce, .. } if nonce == "7002" => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn a_menu_of_several_options_sends_its_picks_and_shows_their_emoji() {
    use icebreak_discord_proto::components::Row;
    let fixture =
        Fixture::start("a_menu_of_several_options_sends_its_picks_and_shows_their_emoji").await;
    let mut live = fixture.discord.live();
    let menus: Vec<_> = fixture
        .deploy
        .components
        .iter()
        .flat_map(|card| &card.rows)
        .filter_map(|row| match row {
            Row::Select {
                custom_id,
                options,
                max_values,
                text,
                ..
            } => Some((custom_id.as_str(), options, *max_values, text.as_str())),
            _ => None,
        })
        .collect();
    let [(_, environments, 1, _), ("checks", checks, 3, picked)] = menus.as_slice() else {
        panic!("the deploy message's two menus: {menus:?}");
    };
    assert_eq!(environments[0].emoji.as_deref(), Some("🧪"));
    assert_eq!(*picked, "🧩 Unit tests");
    assert_eq!(checks[2].description.as_deref(), Some("Takes ten minutes"));
    let mut pick = fixture.click("9000", 3, "checks");
    if let Interaction::Component { values, .. } = &mut pick {
        *values = Some(vec!["unit".into(), "load".into()]);
    }
    assert!(fixture.discord.interact(&pick).await.unwrap());
    assert_eq!(
        fixture.sent()[0]["data"],
        json!({"component_type": 3, "custom_id": "checks", "type": 3, "values": ["unit", "load"]})
    );
    let updated = live_where(&mut live, |live| match live {
        Live::Updated(message) if message.id == fixture.deploy.id => Some(message),
        _ => None,
    })
    .await;
    assert!(
        updated.content.ends_with("for unit, load"),
        "{}",
        updated.content
    );
}
