use super::*;

/// Safety Setup and Bans in Server Settings, as Discord's client uses
/// them; part of [`talks_to_the_fake_server`], whose session it shares.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn moderates_as_discords_client_does() {
    let fixture = Fixture::start("moderates_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    use icebreak_discord_api::mfa::Method;
    use serde_json::json;
    // Safety Setup's levels, saved with the guild's PATCH.
    let settings = discord
        .save_guild_settings(
            guild,
            &json!({"verification_level": 3, "explicit_content_filter": 1}),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            settings.verification_level,
            settings.explicit_content_filter
        ),
        (3, 1)
    );
    // Its switches are features of the server's, sent with the others it has,
    // and Activity Alerts go to a text channel.
    let members = "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY";
    let general = "1400000000000000102";
    let settings = discord
        .save_guild_settings(
            guild,
            &json!({"features": [members], "safety_alerts_channel_id": general}),
        )
        .await
        .unwrap();
    assert!(settings.has(members));
    assert_eq!(settings.alerts_channel.as_deref(), Some(general));
    let prune = json!({"features": [members, "PRUNE_REQUIRES_ADMIN"]});
    assert!(
        discord.save_guild_settings(guild, &prune).await.is_err(),
        "only the owner restricts pruning"
    );
    post_control(server, "/_control/guild", r#"{"features": ["COMMUNITY"]}"#);
    assert!(
        discord
            .save_guild_settings(guild, &json!({"verification_level": 0}))
            .await
            .is_err(),
        "a Community server can't have none"
    );

    // Only the owner, with 2FA on, has moderators need it, and confirms.
    assert!(discord.set_mfa_level(guild, 1).await.is_err());
    post_control(
        server,
        "/_control/guild",
        r#"{"owner": "1400000000000000001", "alice_mfa": true, "features": []}"#,
    );
    snapshot_where(discord, |snapshot| {
        snapshot
            .account
            .as_ref()
            .is_some_and(|account| account.mfa_enabled)
    })
    .await;
    let mut live = discord.live();
    let set = tokio::spawn({
        let (discord, guild) = (discord.clone(), guild.to_owned());
        async move {
            discord
                .stepping_up(|| discord.set_mfa_level(&guild, 1))
                .await
        }
    });
    let id = live_where(&mut live, |live| match live {
        Live::MfaRequired { id, .. } => Some(id),
        _ => None,
    })
    .await;
    discord
        .finish_mfa(id, Method::Totp, "123456")
        .await
        .unwrap();
    assert_eq!(set.await.unwrap().unwrap().mfa_level, 1);
    post_control(server, "/_control/guild-reset", "");
    snapshot_where(discord, |snapshot| {
        snapshot
            .account
            .as_ref()
            .is_some_and(|account| !account.mfa_enabled)
    })
    .await;

    // Bans, a page at a time by id, and Discord's search by name or id.
    let (mallory, trent) = ("1400000000000000901", "1400000000000000902");
    let bans = discord.bans(guild, None).await.unwrap();
    let listed: Vec<(&str, &str, Option<&str>)> = bans
        .iter()
        .map(|ban| {
            (
                ban.user.id.as_str(),
                ban.user.username.as_str(),
                ban.reason.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (mallory, "mallory", Some("Spamming invites in #general")),
            (trent, "trent_42", None)
        ]
    );
    let after = discord.bans(guild, Some(mallory)).await.unwrap();
    assert_eq!(after.len(), 1);
    let found = discord.search_bans(guild, "MAL").await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].user.global_name.as_deref(), Some("Mallory"));
    let found = discord
        .search_bans(guild, &format!("nobody, {trent}"))
        .await
        .unwrap();
    assert_eq!(found[0].user.id, trent);

    // Revoke Ban, which GUILD_BAN_REMOVE follows.
    discord.unban(guild, mallory).await.unwrap();
    live_where(&mut live, |live| match live {
        Live::ServerBan {
            ban, banned: false, ..
        } if ban.user.id == mallory => Some(()),
        _ => None,
    })
    .await;
    assert!(
        discord.unban(guild, mallory).await.is_err(),
        "no longer banned"
    );

    // Audit Log, newest first: the unban, then the 2FA requirement and
    // the levels set above.
    let actions = |log: &serde_json::Value| -> Vec<u64> {
        log["audit_log_entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["action_type"].as_u64().unwrap())
            .collect()
    };
    let log = discord.audit_log(guild, None, None, None).await.unwrap();
    let newest = &log["audit_log_entries"][0];
    assert_eq!(
        (newest["action_type"].as_u64(), newest["target_id"].as_str()),
        (Some(23), Some(mallory))
    );
    assert_eq!(newest["user_id"], "1400000000000000001");
    assert_eq!(actions(&log)[1..3], [1, 1]);
    assert_eq!(
        log["audit_log_entries"][1]["changes"][0]["key"],
        "mfa_level"
    );
    // By Bob, and by action.
    let bob = "1400000000000000002";
    let by_bob = discord
        .audit_log(guild, None, Some(bob), None)
        .await
        .unwrap();
    assert_eq!(actions(&by_bob), [24, 24, 22, 22, 13, 1]);
    assert!(
        by_bob["users"]
            .as_array()
            .unwrap()
            .iter()
            .any(|user| user["id"] == bob && user["username"] == "bob")
    );
    let bans = discord
        .audit_log(guild, None, None, Some(22))
        .await
        .unwrap();
    assert!(actions(&bans).iter().all(|action| *action == 22));
    // A ban's own entry alone, and none once the log has none.
    let log = discord.latest_audit(guild, 22, trent).await.unwrap();
    assert_eq!(actions(&log), [22]);
    assert_eq!(log["audit_log_entries"][0]["target_id"], trent);
    assert_eq!(log["audit_log_entries"][0]["user_id"], bob);
    let log = discord.latest_audit(guild, 20, trent).await.unwrap();
    assert!(actions(&log).is_empty(), "never kicked");
    // Fifty at a time, from before the last.
    post_control(server, "/_control/audit-entries", r#"{"count": 60}"#);
    let first = discord
        .audit_log(guild, None, Some(bob), None)
        .await
        .unwrap();
    assert_eq!(actions(&first).len(), 50);
    let last = first["audit_log_entries"][49]["id"].as_str().unwrap();
    let next = discord
        .audit_log(guild, Some(last), Some(bob), None)
        .await
        .unwrap();
    assert_eq!(actions(&next).len(), 16);
    post_control(server, "/_control/audit-reset", "");
    post_control(server, "/_control/members-reset", "");
}

/// Members and Invites in Server Settings, as Discord's client asks for
/// them; part of [`talks_to_the_fake_server`], whose session it shares.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn lists_members_and_invites_as_discords_client_does() {
    let fixture = Fixture::start("lists_members_and_invites_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    use icebreak_discord_api::api::MembersSearch;
    use serde_json::json;
    let search = |body: serde_json::Value| async move {
        match discord.members_search(guild, &body).await.unwrap() {
            MembersSearch::Found(found) => {
                icebreak_discord_proto::server_settings::parse_members_search(&found)
            }
            MembersSearch::Indexing(wait) => panic!("indexing for {wait} s"),
        }
    };
    let names = |found: &[icebreak_discord_proto::server_settings::FoundMember]| {
        found
            .iter()
            .map(|member| member.user.username.clone())
            .collect::<Vec<_>>()
    };
    // Newest first, with how each joined.
    let (found, total) = search(json!({"or_query": {}, "and_query": {}, "limit": 250})).await;
    assert_eq!(names(&found), ["dave", "carol", "alice", "bob"]);
    assert_eq!(total, Some(4));
    assert_eq!(
        (found[1].join_source, found[1].invite_code.as_deref()),
        (5, Some("carol1"))
    );
    assert!(found[1].unusual_dms_until > 0 && found[0].unusual_dms_until == 0);
    // By name or id, and in another order.
    let carol = found[1].user.id.clone();
    let (found, _) = search(json!({"or_query": {}, "and_query": {
        "usernames": {"or_query": ["BO"]}, "user_id": {"or_query": [carol]}}, "limit": 250}))
    .await;
    assert!(found.is_empty(), "both must match, as and_query asks");
    let (found, _) = search(
        json!({"or_query": {}, "and_query": {"usernames": {"or_query": ["bo", "car"]}},
               "limit": 250, "sort": 2}),
    )
    .await;
    assert_eq!(names(&found), ["bob", "carol"]);
    // A chunk at a time, after the last member of the one before.
    post_control(server, "/_control/members", r#"{"count": 260}"#);
    let (first, total) = search(json!({"or_query": {}, "and_query": {}, "limit": 250})).await;
    assert_eq!((first.len(), total), (250, Some(264)));
    let last = first.last().unwrap();
    let (rest, _) = search(json!({"or_query": {}, "and_query": {}, "limit": 250,
        "after": {"guild_joined_at": last.joined_at, "user_id": last.user.id}}))
    .await;
    assert_eq!(
        names(&rest),
        [
            "member_10",
            "member_9",
            "member_8",
            "member_7",
            "member_6",
            "member_5",
            "member_4",
            "member_3",
            "member_2",
            "member_1",
            "dave",
            "carol",
            "alice",
            "bob"
        ]
    );
    // While Discord indexes the server, it asks to wait.
    post_control(
        server,
        "/_control/members",
        r#"{"indexing": true, "count": 0}"#,
    );
    assert!(matches!(
        discord
            .members_search(guild, &json!({"or_query": {}, "and_query": {}, "limit": 250}))
            .await
            .unwrap(),
        MembersSearch::Indexing(wait) if wait > 0.0
    ));

    // Invites, and revoking one.
    let invites = discord.guild_invites(guild).await.unwrap();
    let codes: Vec<&str> = invites.iter().map(|invite| invite.code.as_str()).collect();
    assert!(codes.starts_with(&["bobinvite", "carol1"]), "{codes:?}");
    let carols = &invites[1];
    assert_eq!(
        (carols.uses, carols.max_uses, carols.roles.len()),
        (3, 10, 1)
    );
    assert!(carols.expires.is_some() && invites[0].expires.is_none());
    assert_eq!(carols.channel.as_ref().unwrap().1, "general");
    discord.revoke_invite("carol1").await.unwrap();
    assert!(discord.revoke_invite("carol1").await.is_err());
    assert!(
        !discord
            .guild_invites(guild)
            .await
            .unwrap()
            .iter()
            .any(|invite| invite.code == "carol1")
    );

    // Security Actions: invites paused for two hours, then resumed, which
    // GUILD_UPDATE tells.
    let mut live = discord.live();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let (invites, dms) = discord.pause_server(guild, true, false, 2).await.unwrap();
    assert!(invites.is_some_and(|until| until.abs_diff(now + 7200) < 60));
    assert_eq!(dms, None);
    live_where(&mut live, |live| match live {
        Live::ServerSettings {
            guild: changed,
            settings,
        } if changed == guild && settings.invites_paused_until == invites => Some(()),
        _ => None,
    })
    .await;
    assert_eq!(
        discord.pause_server(guild, false, false, 2).await.unwrap(),
        (None, None)
    );
    post_control(server, "/_control/guild-reset", "");
}

/// Transfer Ownership and Delete Server, as the server's owner: by the code
/// Discord emails without 2FA, or by confirming with it; part of
/// [`talks_to_the_fake_server`].
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn gives_up_the_server_as_discords_client_does() {
    let fixture = Fixture::start("gives_up_the_server_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    use icebreak_discord_api::mfa::Method;
    let (alice, bob) = ("1400000000000000001", "1400000000000000002");
    let code = |error: anyhow::Error| icebreak_discord_api::api::code(&error);
    let owner = |id: &'static str| {
        move |snapshot: &Snapshot| {
            snapshot
                .servers
                .iter()
                .any(|known| known.id == guild && known.owner_id.as_deref() == Some(id))
        }
    };
    // Bob's, so not hers to give or delete.
    assert_eq!(
        code(discord.delete_guild(guild).await.unwrap_err()),
        Some(50013)
    );
    post_control(
        server,
        "/_control/guild",
        &format!(r#"{{"owner": "{alice}"}}"#),
    );
    snapshot_where(discord, owner(alice)).await;

    // Without 2FA, the code Discord emails gives it away.
    let account = snapshot_where(discord, |snapshot| snapshot.account.is_some()).await;
    assert!(account.account.as_ref().unwrap().has_email);
    assert_eq!(
        code(discord.transfer_guild(guild, bob, None).await.unwrap_err()),
        Some(50035)
    );
    discord.send_guild_pincode(guild).await.unwrap();
    assert!(
        discord
            .transfer_guild(guild, bob, Some("000000"))
            .await
            .is_err()
    );
    discord
        .transfer_guild(guild, bob, Some("424242"))
        .await
        .unwrap();
    snapshot_where(discord, owner(bob)).await;

    // With 2FA, confirming it does; then deleting the server takes it away.
    post_control(
        server,
        "/_control/guild",
        &format!(r#"{{"owner": "{alice}", "alice_mfa": true}}"#),
    );
    snapshot_where(discord, owner(alice)).await;
    let mut live = discord.live();
    let confirm = |id| discord.finish_mfa(id, Method::Totp, "123456");
    let transfer = tokio::spawn({
        let (discord, guild) = (discord.clone(), guild.to_owned());
        async move {
            discord
                .stepping_up(|| discord.transfer_guild(&guild, bob, None))
                .await
        }
    });
    let id = live_where(&mut live, |live| match live {
        Live::MfaRequired { id, .. } => Some(id),
        _ => None,
    })
    .await;
    confirm(id).await.unwrap();
    transfer.await.unwrap().unwrap();
    snapshot_where(discord, owner(bob)).await;
    post_control(
        server,
        "/_control/guild",
        &format!(r#"{{"owner": "{alice}"}}"#),
    );
    snapshot_where(discord, owner(alice)).await;
    let delete = tokio::spawn({
        let (discord, guild) = (discord.clone(), guild.to_owned());
        async move { discord.stepping_up(|| discord.delete_guild(&guild)).await }
    });
    let id = live_where(&mut live, |live| match live {
        Live::MfaRequired { id, .. } => Some(id),
        _ => None,
    })
    .await;
    confirm(id).await.unwrap();
    delete.await.unwrap().unwrap();
    snapshot_where(discord, |snapshot| {
        !snapshot.servers.iter().any(|known| known.id == guild)
    })
    .await;
    post_control(server, "/_control/rejoin", "");
    snapshot_where(discord, |snapshot| {
        snapshot.servers.iter().any(|known| known.id == guild)
    })
    .await;
    post_control(server, "/_control/guild-reset", "");
    snapshot_where(discord, owner(bob)).await;
}
