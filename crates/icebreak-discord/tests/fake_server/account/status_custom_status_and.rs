use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn status_custom_status_and_game_sharing_keep_each_other() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("status_custom_status_and_game_sharing_keep_each_other").await;
    snapshot_where(&discord, |snapshot| snapshot.custom_status.is_some()).await;
    // A new custom status keeps the status: Discord resets what a write of
    // the settings' status leaves out.
    discord.set_status("dnd").await.unwrap();
    let away = CustomStatus {
        text: "Fixing the bridge".into(),
        emoji_name: Some("🔧".into()),
        ..Default::default()
    };
    discord.set_custom_status(Some(away.clone())).await.unwrap();
    let settings = status_settings(server);
    assert_eq!(settings.status.as_deref(), Some("dnd"));
    assert_eq!(settings.custom, Some(Some(away.clone())));
    presence_where(server, |presence| {
        presence["status"] == "dnd" && presence["activities"][0]["emoji"]["name"] == "🔧"
    })
    .await;
    // Sharing games or not keeps both.
    discord.set_show_game(false).await.unwrap();
    let settings = status_settings(server);
    assert_eq!(
        (
            settings.status.as_deref(),
            settings.custom,
            settings.show_game
        ),
        (Some("dnd"), Some(Some(away.clone())), Some(false))
    );
    // A new status keeps the custom status and the game sharing.
    discord.set_status("idle").await.unwrap();
    let settings = status_settings(server);
    assert_eq!(
        (
            settings.status.as_deref(),
            settings.custom,
            settings.show_game
        ),
        (Some("idle"), Some(Some(away.clone())), Some(false))
    );
    presence_where(server, |presence| {
        presence["status"] == "idle" && presence["activities"][0]["state"] == "Fixing the bridge"
    })
    .await;
    // Two saves at once each keep what the other changed.
    let lunch = CustomStatus {
        text: "Lunch".into(),
        ..Default::default()
    };
    let (status, custom) = tokio::join!(
        discord.set_status("dnd"),
        discord.set_custom_status(Some(lunch.clone()))
    );
    status.unwrap();
    custom.unwrap();
    let settings = status_settings(server);
    assert_eq!(
        (
            settings.status.as_deref(),
            settings.custom,
            settings.show_game
        ),
        (Some("dnd"), Some(Some(lunch)), Some(false))
    );
    presence_where(server, |presence| {
        presence["status"] == "dnd" && presence["activities"][0]["state"] == "Lunch"
    })
    .await;
    // Two changes to the same field keep the order they were asked in,
    // however their requests end up going.
    let idle_later = discord.set_status("idle");
    let invisible = discord.set_status("invisible");
    invisible.await.unwrap();
    idle_later.await.unwrap();
    assert_eq!(
        status_settings(server).status.as_deref(),
        Some("invisible"),
        "the last asked for wins"
    );
    presence_where(server, |presence| presence["status"] == "invisible").await;
    // As in Discord's client, each change starts from the settings Discord
    // sent, never from asking for them.
    let answer: serde_json::Value =
        serde_json::from_str(&control(server, "GET", "/_control/settings", "")).unwrap();
    assert_eq!(answer["reads"], 0, "no GET /users/@me/settings-proto/1");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn shows_the_accounts_own_activities_from_its_other_sessions() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("shows_the_accounts_own_activities_from_its_other_sessions").await;
    // A custom status has its own line, so this session shows nothing yet.
    let snapshot = snapshot_where(&discord, |snapshot| snapshot.custom_status.is_some()).await;
    assert!(snapshot.own_activities.is_empty());
    // Her phone plays a song, which her own profile shows, as Discord's
    // client shows another session's activities.
    post_control(server, "/_control/other-session", "");
    let snapshot = snapshot_where(&discord, |snapshot| !snapshot.own_activities.is_empty()).await;
    let song = &snapshot.own_activities[0];
    assert_eq!(song.kind, icebreak_discord_proto::activity::Kind::Listening);
    assert_eq!(song.details.as_deref(), Some("Song on the phone"));
    assert!(song.start.is_some() && song.end.is_some());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn fetches_the_activity_feed_and_who_a_channel_may_show() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        bob,
        ..
    } = Fixture::start("activity_feed").await;
    let feed = discord.activity_feed().await.unwrap();
    assert_eq!(feed.refresh_token.as_deref(), Some("fake-feed-token"));
    assert_eq!(feed.wait_ms, Some(300_000));
    let titles: Vec<&str> = feed.entries.iter().map(|entry| &*entry.title).collect();
    assert_eq!(
        titles,
        [
            "Factorio",
            "Marconi Union",
            "Celeste",
            "Factorio",
            "Marconi Union",
            "Nobody's game",
        ],
    );
    assert!(feed.entries[0].live);
    assert!(!feed.entries[2].live);
    assert_eq!(feed.entries[3].hours, Some(13));
    assert_eq!(feed.entries[4].tracks, Some(31));

    // The second asks from where the first left off.
    discord.activity_feed().await.unwrap();
    let fetches = control(server, "GET", "/_control/activity-fetches", "");
    assert_eq!(fetches, r#"[null,"fake-feed-token"]"#);

    let mut live = discord.live();
    post_control(server, "/_control/activity-stale", "");
    let stale = live_where(&mut live, |event| match event {
        Live::ActivityFeedStale { refresh_after_ms } => Some(refresh_after_ms),
        _ => None,
    })
    .await;
    assert_eq!(stale, Some(0));

    let users: Vec<std::sync::Arc<str>> = feed
        .entries
        .iter()
        .map(|entry| entry.author.clone())
        .collect();
    let people = discord.activity_people(&guild, &general, &users).await;
    assert!(people.iter().any(|person| &*person.id == bob.as_str()));
    assert!(
        people
            .iter()
            .all(|person| &*person.id != "1400000000000000999"),
        "someone in no server shared with the account stays out",
    );
    assert_eq!(
        people
            .iter()
            .find(|person| &*person.id == bob.as_str())
            .map(|person| &*person.name),
        Some("Bob"),
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn lists_the_accounts_recent_mentions() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        bob,
        ..
    } = Fixture::start("recent_mentions").await;
    // Nothing has mentioned her yet.
    assert!(
        discord
            .recent_mentions(true, true, None)
            .await
            .unwrap()
            .is_empty()
    );

    post_control(server, "/_control/mention", "");
    post_control(server, "/_control/mention", "");
    let mentions = discord.recent_mentions(true, true, None).await.unwrap();
    assert_eq!(mentions.len(), 2);
    // Discord's list is newest first, and each message keeps its server.
    assert!(mentions[0].order() > mentions[1].order());
    let message = &mentions[0];
    assert_eq!(message.channel_id, general);
    assert_eq!(message.guild_id.as_deref(), Some(guild.as_str()));
    assert_eq!(message.author_id, bob);
    assert_eq!(message.author, "Bob", "learned by its own name");
    assert!(message.content.contains("are you in for co-op tonight?"));
    assert!(
        message
            .mentions
            .iter()
            .any(|user| user == "1400000000000000001"),
        "it mentions Alice"
    );
    // Every way Bob calls on her lists: by name, through her Crew role,
    // with @everyone and @here, and in a reply to her message; not through
    // Mods, which she lacks, nor the one that names nobody.
    post_control(server, "/_control/mentions", "");
    let mentions = discord.recent_mentions(true, true, None).await.unwrap();
    assert_eq!(mentions.len(), 2 + 5);
    assert!(
        mentions
            .windows(2)
            .all(|pair| pair[0].order() > pair[1].order()),
        "newest first"
    );
    assert!(
        mentions
            .iter()
            .any(|message| message.replies_to("1400000000000000001")),
        "a reply that pings her lists"
    );
    // The filter's boxes go as `everyone` and `roles`: without @everyone
    // the @everyone and @here pings go, without roles the Crew one, and
    // what names her or replies to her stays either way.
    let without_everyone = discord.recent_mentions(false, true, None).await.unwrap();
    assert_eq!(without_everyone.len(), 2 + 3);
    assert!(
        !without_everyone
            .iter()
            .any(|message| message.mention_everyone)
    );
    let without_roles = discord.recent_mentions(true, false, None).await.unwrap();
    assert_eq!(without_roles.len(), 2 + 4);
    assert!(
        without_roles
            .iter()
            .all(|message| message.mention_roles.is_empty())
    );
    let named_only = discord.recent_mentions(false, false, None).await.unwrap();
    assert_eq!(named_only.len(), 2 + 2);
    // `guild_id` keeps to one server's.
    let here = discord
        .recent_mentions(true, true, Some(guild.as_str()))
        .await
        .unwrap();
    assert_eq!(here.len(), mentions.len());
    let elsewhere = discord
        .recent_mentions(true, true, Some("1"))
        .await
        .unwrap();
    assert!(elsewhere.is_empty(), "no mention in another server");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn resumes_the_gateway() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("resumes_the_gateway").await;
    let mut live = discord.live();
    // Discord asks the gateway to reconnect: the session resumes, without a
    // new identify, and carries on.
    post_control(server, "/_control/gateway-reconnect", "");
    timeout(WAIT, async {
        while super::control(server, "GET", "/_control/sessions", "")
            != r#"{"identifies":1,"resumes":1}"#
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the session didn't resume");
    post_control(server, "/_control/typing", "");
    live_where(&mut live, |event| {
        matches!(event, Live::Typing { .. }).then_some(())
    })
    .await;
    assert_eq!(discord.snapshots().borrow().status, Status::Online);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn keeps_two_accounts_and_switches_between_them() {
    let Fixture { _fake, discord, .. } =
        Fixture::start("keeps_two_accounts_and_switches_between_them").await;
    // Alice is linked and active. Linking Bea makes her the active one, and
    // the fake answers each login as its own account.
    let alice = token::listing().unwrap().active.unwrap();
    token::store(client::TEST_SECOND_TOKEN).unwrap();
    let listing = token::listing().unwrap();
    assert_eq!(listing.accounts.len(), 2);
    let bea = listing.active.clone().unwrap();
    assert_ne!(bea, alice);
    assert_eq!(token::load().unwrap(), client::TEST_SECOND_TOKEN);
    let me = Api::new(token::load().unwrap())
        .unwrap()
        .me()
        .await
        .unwrap();
    assert_eq!(me.username, "bea");
    assert_eq!(me.global_name.as_deref(), Some("Bea"));

    // A session of hers connects, and the switcher gets her name and picture
    // once it has.
    let hers = Discord::start(token::load().unwrap()).unwrap();
    snapshot_where(&hers, |snapshot| snapshot.status == Status::Online).await;
    timeout(WAIT, async {
        while !token::listing()
            .unwrap()
            .accounts
            .iter()
            .any(|account| account.id == bea && account.username == "bea")
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("the account wasn't described once it connected");
    drop(hers);

    // Switching back gives Alice's login again; logging Bea out leaves her.
    token::switch(&alice).unwrap();
    assert_eq!(token::load().unwrap(), client::TEST_TOKEN);
    let me = Api::new(token::load().unwrap())
        .unwrap()
        .me()
        .await
        .unwrap();
    assert_eq!(me.username, "alice");
    assert_eq!(token::forget_account(&bea).unwrap(), Some(alice.clone()));
    assert_eq!(token::listing().unwrap().accounts.len(), 1);
    assert_eq!(token::load().unwrap(), client::TEST_TOKEN);
    drop(discord);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn links_by_qr_code() {
    let Fixture { _fake, server, .. } = Fixture::start("links_by_qr_code").await;
    // Linking by QR code: the code shows, Alice scans it and confirms on her
    // phone, and the login arrives.
    let (steps, mut shown) = tokio::sync::mpsc::unbounded_channel();
    let linking = tokio::spawn(remote_auth::link(move |step| {
        let _ = steps.send(step);
    }));
    let Step::Code(code) = next_step(&mut shown).await else {
        panic!("no code")
    };
    assert!(code.starts_with("https://discord.com/ra/"), "{code}");
    post_control(server, "/_control/qr-scan", "");
    assert!(matches!(next_step(&mut shown).await, Step::Scanned { name, .. } if name == "alice"));
    post_control(server, "/_control/qr-confirm", "");
    let login = timeout(WAIT, linking).await.unwrap().unwrap().unwrap();
    assert_eq!(login, client::TEST_TOKEN);

    // Saying no on the phone stops linking.
    let (steps, mut shown) = tokio::sync::mpsc::unbounded_channel();
    let linking = tokio::spawn(remote_auth::link(move |step| {
        let _ = steps.send(step);
    }));
    assert!(matches!(next_step(&mut shown).await, Step::Code(_)));
    post_control(server, "/_control/qr-cancel", "");
    let refused = timeout(WAIT, linking).await.unwrap().unwrap().unwrap_err();
    assert_eq!(
        refused.downcast_ref(),
        Some(&remote_auth::Stopped::Cancelled)
    );

    // Exercise a normal gateway close after phone approval. A valid ticket
    // can still answer two successive challenges, each with its own data.
    post_control(server, "/_control/qr-captcha?twice", "");
    let (steps, mut shown) = tokio::sync::mpsc::unbounded_channel();
    let linking = tokio::spawn(remote_auth::link(move |step| {
        let _ = steps.send(step);
    }));
    assert!(matches!(next_step(&mut shown).await, Step::Code(_)));
    post_control(server, "/_control/qr-scan", "");
    assert!(matches!(next_step(&mut shown).await, Step::Scanned { .. }));
    post_control(server, "/_control/qr-confirm?close", "");
    let browser = reqwest::Client::new();
    for (rqdata, solution) in [
        ("fake-rqdata", "solved"),
        ("second-rqdata", "second-solution"),
    ] {
        let Step::Captcha(page) = next_step(&mut shown).await else {
            panic!("no captcha")
        };
        let html = browser
            .get(&page)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(html.contains(r#""fake-sitekey""#));
        assert!(html.contains(rqdata));
        let answer = browser.post(&page).body(solution).send().await.unwrap();
        assert_eq!(answer.status(), reqwest::StatusCode::NO_CONTENT);
    }
    let login = timeout(WAIT, linking).await.unwrap().unwrap().unwrap();
    assert_eq!(login, client::TEST_TOKEN);

    // Icebreak sent back the device cookie the API set, once it had it: the API
    // set it once, or twice if the first requests went together.
    let cookies: serde_json::Value =
        serde_json::from_str(&super::control(server, "GET", "/_control/cookies", "")).unwrap();
    // The cookie jar outlives each test's fake, so this one may find it
    // already set.
    assert!(cookies["returned"].as_u64().unwrap() > 0, "{cookies}");
    assert!(cookies["set"].as_u64().unwrap() <= 2, "{cookies}");
}
