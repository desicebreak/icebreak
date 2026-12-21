use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn reports_a_rejected_qr_ticket_after_two_captchas() {
    let Fixture { _fake, server, .. } =
        Fixture::start("reports_a_rejected_qr_ticket_after_two_captchas").await;
    post_control(server, "/_control/qr-captcha?twice&reject", "");
    let (steps, mut shown) = tokio::sync::mpsc::unbounded_channel();
    let linking = tokio::spawn(remote_auth::link(move |step| {
        let _ = steps.send(step);
    }));
    assert!(matches!(next_step(&mut shown).await, Step::Code(_)));
    post_control(server, "/_control/qr-scan", "");
    assert!(matches!(next_step(&mut shown).await, Step::Scanned { .. }));
    post_control(server, "/_control/qr-confirm", "");
    let browser = reqwest::Client::new();
    for solution in ["solved", "second-solution"] {
        let Step::Captcha(page) = next_step(&mut shown).await else {
            panic!("no captcha");
        };
        let status = browser
            .post(&page)
            .body(solution)
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(status, reqwest::StatusCode::NO_CONTENT);
    }
    let error = timeout(WAIT, linking).await.unwrap().unwrap().unwrap_err();
    assert_eq!(icebreak_discord_api::api::code(&error), Some(20042));
    assert_eq!(
        error.to_string(),
        "Discord rejected the QR sign-in ticket. Try again with a new code."
    );
    assert!(shown.recv().await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn refreshes_the_login_and_signs_out() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        ..
    } = Fixture::start("refreshes_the_login_and_signs_out").await;
    // Discord refreshes the login in a READY: Icebreak asks with the new one
    // from then on, and keeps it. The fake takes only the latest, and hands
    // the first back the same way for the tests after these.
    for login in ["icebreak-refreshed-token", client::TEST_TOKEN] {
        post_control(server, "/_control/refresh-token", login);
        timeout(Duration::from_secs(30), async {
            while token::load().unwrap() != login {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("the refreshed login wasn't kept");
        discord.own_profile(Some(&guild)).await.unwrap();
    }

    // Signing out ends the session on Discord.
    discord.logout().await.unwrap();
    assert_eq!(super::control(server, "GET", "/_control/logouts", ""), "1");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn unlinking_ends_only_the_session_icebreak_made() {
    use icebreak_discord_api::token::Origin;
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("unlinking_ends_only_the_session_icebreak_made").await;
    let logouts = || super::control(server, "GET", "/_control/logouts", "");

    // A login an earlier version linked, with nothing saying how: it may be
    // another app's, so its session stays.
    token::forget().unwrap();
    token::store(client::TEST_TOKEN).unwrap();
    assert_eq!(token::origin(), Origin::Unknown);
    assert!(!discord.sign_out(token::origin()).await.unwrap());
    assert_eq!(logouts(), "0");

    // A pasted token: the app or browser it came from stays signed in.
    token::store_as(client::TEST_TOKEN, Origin::Pasted).unwrap();
    assert_eq!(token::origin(), Origin::Pasted);
    assert!(!discord.sign_out(token::origin()).await.unwrap());
    assert_eq!(logouts(), "0");

    // Icebreak's own login, by QR code, keeps how it was linked when Discord
    // refreshes it.
    token::store_as(client::TEST_TOKEN, Origin::Qr).unwrap();
    token::refresh(client::TEST_TOKEN, "icebreak-refreshed-token").unwrap();
    assert_eq!(token::origin(), Origin::Qr);
    token::refresh("icebreak-refreshed-token", client::TEST_TOKEN).unwrap();
    assert_eq!(token::origin(), Origin::Qr);

    // Each account keeps its own: Bea's pasted token, linked beside Alice's
    // QR login, is the active one, and her session stays.
    let alice = token::listing().unwrap().active.unwrap();
    token::store_as(client::TEST_SECOND_TOKEN, Origin::Pasted).unwrap();
    let bea = token::listing().unwrap().active.unwrap();
    assert_ne!(bea, alice);
    assert_eq!(token::origin(), Origin::Pasted);
    assert_eq!(token::origin_of(&alice), Origin::Qr);
    assert_eq!(token::origin_of(&bea), Origin::Pasted);
    // Logging Bea out leaves Alice active, still a QR login, whose session
    // unlinking ends.
    assert_eq!(token::forget_account(&bea).unwrap(), Some(alice.clone()));
    assert_eq!(token::origin(), Origin::Qr);
    assert!(discord.sign_out(token::origin()).await.unwrap());
    assert_eq!(logouts(), "1");
}

/// What linking showed next.
pub(super) async fn next_step(shown: &mut tokio::sync::mpsc::UnboundedReceiver<Step>) -> Step {
    timeout(WAIT, shown.recv())
        .await
        .expect("timed out linking")
        .expect("linking stopped")
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn channel_favorites_sync_both_directions_and_preserve_settings() {
    use icebreak_discord_proto::favorites;
    let Fixture {
        _fake,
        discord,
        server,
        general,
        snapshot,
        ..
    } = Fixture::start("channel_favorites").await;
    let before = status_settings(server);
    let dm = snapshot
        .conversations
        .iter()
        .find(|dm| !dm.group && !dm.request && !dm.spam)
        .unwrap();
    // Concurrent edits in this client are serialized read/modify/write operations.
    let group = snapshot
        .conversations
        .iter()
        .find(|dm| dm.group && !dm.request && !dm.spam)
        .unwrap();
    let (a, b, c) = tokio::join!(
        discord.favorite_channel(&general, true),
        discord.favorite_channel(&dm.id, true),
        discord.favorite_channel(&group.id, true)
    );
    a.unwrap();
    b.unwrap();
    c.unwrap();
    let general_id = general.parse().unwrap();
    let dm_id = dm.id.parse().unwrap();
    let group_id = group.id.parse().unwrap();
    let saved = snapshot_where(&discord, |snapshot| {
        snapshot.favorites.contains(general_id)
            && snapshot.favorites.contains(dm_id)
            && snapshot.favorites.contains(group_id)
    })
    .await;
    assert_eq!(
        saved
            .favorites
            .entries
            .iter()
            .find(|entry| entry.id == dm_id)
            .unwrap()
            .channel_type,
        Some(1)
    );
    assert_eq!(
        saved
            .favorites
            .entries
            .iter()
            .find(|entry| entry.id == group_id)
            .unwrap()
            .channel_type,
        Some(3)
    );
    assert_eq!(status_settings(server), before);
    // A different Discord client changes Favorites, and this gateway follows it.
    let settings: serde_json::Value =
        serde_json::from_str(&control(server, "GET", "/_control/settings", "")).unwrap();
    let removed = favorites::change(
        settings["settings"].as_str().unwrap(),
        general_id,
        0,
        false,
        false,
    )
    .unwrap()
    .unwrap();
    post_control(
        server,
        "/_control/settings",
        &serde_json::json!({"settings": removed}).to_string(),
    );
    snapshot_where(&discord, |snapshot| {
        !snapshot.favorites.contains(general_id) && snapshot.favorites.contains(dm_id)
    })
    .await;
    post_control(server, "/_control/settings", r#"{"reject_next":true}"#);
    assert!(discord.favorite_channel(&dm.id, false).await.is_err());
    assert!(discord.snapshots().borrow().favorites.contains(dm_id));
    discord.favorite_channel(&dm.id, false).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        !snapshot.favorites.contains(dm_id) && snapshot.favorites.contains(group_id)
    })
    .await;
    discord.favorite_channel(&group.id, false).await.unwrap();
    snapshot_where(&discord, |snapshot| snapshot.favorites.entries.is_empty()).await;
    assert_eq!(status_settings(server), before);
}
