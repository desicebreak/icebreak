use super::*;
use icebreak_discord_api::api::MembersSearch;
use serde_json::{Value, json};

const ALICE: &str = "1400000000000000001";
const DOT: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

/// Members' filters, bulk bans, prune and its place in the channel list, as
/// Discord documents them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn moderates_many_members_at_once() {
    let fixture = Fixture::start("moderates_many_members_at_once").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    // The owner may all of it.
    post_control(
        server,
        "/_control/guild",
        &json!({ "owner": ALICE }).to_string(),
    );
    let names = |and: Value, or: Value| async move {
        let body = json!({"or_query": or, "and_query": and, "limit": 250});
        match discord.members_search(guild, &body).await.unwrap() {
            MembersSearch::Found(found) => {
                icebreak_discord_proto::server_settings::parse_members_search(&found)
                    .0
                    .into_iter()
                    .map(|member| member.user.username)
                    .collect::<Vec<_>>()
            }
            MembersSearch::Indexing(wait) => panic!("indexing for {wait} s"),
        }
    };
    for (filter, found) in [
        (json!({"join_source_type": {"or_query": [5]}}), "carol"),
        (
            json!({"source_invite_code": {"or_query": ["carol1"]}}),
            "carol",
        ),
        (json!({"did_rejoin": true}), "dave"),
    ] {
        assert_eq!(names(filter, json!({})).await, [found]);
    }
    assert!(
        names(json!({"is_pending": true}), json!({}))
            .await
            .is_empty()
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert_eq!(
        names(
            json!({}),
            json!({"safety_signals": {
                "unusual_dm_activity_until": {"range": {"gte": now - 86_400_000}},
                "communication_disabled_until": {"range": {"gte": now}},
            }})
        )
        .await,
        ["carol"]
    );
    assert!(
        names(
            json!({"guild_joined_at": {"range": {"gte": now}}}),
            json!({})
        )
        .await
        .is_empty()
    );

    // Prune counts before it kicks.
    post_control(server, "/_control/members", r#"{"count": 6}"#);
    assert_eq!(discord.prune_count(guild, 30, &[]).await.unwrap(), 2);
    assert_eq!(discord.prune_count(guild, 7, &[]).await.unwrap(), 4);
    assert!(discord.prune_count(guild, 31, &[]).await.is_err());
    discord.prune(guild, 7, &[]).await.unwrap();
    assert_eq!(discord.prune_count(guild, 7, &[]).await.unwrap(), 0);

    // The two left are banned together, with a reason.
    let body = json!({"or_query": {}, "and_query": {"usernames": {"or_query": ["member_"]}}, "limit": 250});
    let MembersSearch::Found(found) = discord.members_search(guild, &body).await.unwrap() else {
        panic!("indexing");
    };
    let (left, _) = icebreak_discord_proto::server_settings::parse_members_search(&found);
    let ids: Vec<String> = left.into_iter().map(|member| member.user.id).collect();
    assert_eq!(ids.len(), 2);
    discord.bulk_ban(guild, &ids, 3600, "raid").await.unwrap();
    let bans = discord.bans(guild, None).await.unwrap();
    let banned = bans.iter().filter(|ban| ids.contains(&ban.user.id));
    assert!(banned.clone().count() == 2);
    assert!(
        banned
            .clone()
            .all(|ban| ban.reason.as_deref() == Some("raid"))
    );
    assert!(discord.bulk_ban(guild, &ids, 0, "").await.is_err());

    // Members in the channel list, among the server's other features.
    post_control(server, "/_control/guild", r#"{"features": ["BANNER"]}"#);
    let shown = "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY";
    let on = discord.show_members_in_channels(guild, true).await.unwrap();
    assert!(on.has(shown) && on.has("BANNER"));
    let off = discord
        .show_members_in_channels(guild, false)
        .await
        .unwrap();
    assert!(!off.has(shown) && off.has("BANNER"));
}

/// Integrations: a webhook made, renamed, moved and deleted, and an app
/// removed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn manages_webhooks_and_integrations() {
    let fixture = Fixture::start("manages_webhooks_and_integrations").await;
    let discord = &fixture.discord;
    let guild = fixture.guild.as_str();
    let general = fixture.general.as_str();
    post_control(
        fixture.server,
        "/_control/guild",
        &json!({ "owner": ALICE }).to_string(),
    );
    let hooks = discord.guild_webhooks(guild).await.unwrap();
    assert_eq!(hooks.len(), 2);
    assert_eq!(hooks[0].user.as_ref().unwrap().username, "bob");
    assert_eq!(
        hooks[1].source,
        Some(("Rune".to_owned(), "releases".to_owned()))
    );
    assert!(hooks[1].token.is_none());

    let made = discord.create_webhook(general, "Builds").await.unwrap();
    assert!(made.token.is_some());
    let renamed = discord
        .modify_webhook(&made.id, "Deploys", general, Some(json!(DOT)))
        .await
        .unwrap();
    assert_eq!(
        (renamed.name.as_str(), renamed.channel_id.as_deref()),
        ("Deploys", Some(general))
    );
    assert!(renamed.avatar.contains("/c0ffee.png"));
    let cleared = discord
        .modify_webhook(&made.id, "Deploys", general, Some(Value::Null))
        .await
        .unwrap();
    assert!(cleared.avatar.contains("/embed/avatars/"));
    for (name, channel) in [("", general), ("x", "1")] {
        let refused = discord.modify_webhook(&made.id, name, channel, None).await;
        assert!(refused.is_err());
    }
    discord.delete_webhook(&made.id).await.unwrap();
    assert!(discord.delete_webhook(&made.id).await.is_err());

    let apps = discord.guild_integrations(guild).await.unwrap();
    let bot = &apps[0];
    assert_eq!(bot.name, "Free Stuff");
    assert!(bot.verified && bot.bot.is_some());
    assert!(
        bot.scopes
            .iter()
            .any(|scope| scope == "applications.commands")
    );
    assert_eq!(bot.user.as_ref().unwrap().username, "bob");
    assert_eq!(apps[2].subscribers, Some(12));
    discord.delete_integration(guild, &bot.id).await.unwrap();
    assert_eq!(discord.guild_integrations(guild).await.unwrap().len(), 3);
}

/// Manage on Integrations: Twitch's rules, connecting an account, and who
/// may use an app's commands.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn manages_services_and_command_permissions() {
    let fixture = Fixture::start("manages_services_and_command_permissions").await;
    let discord = &fixture.discord;
    let guild = fixture.guild.as_str();
    post_control(
        fixture.server,
        "/_control/guild",
        &json!({ "owner": ALICE }).to_string(),
    );
    let apps = discord.guild_integrations(guild).await.unwrap();
    let twitch = &apps[2];
    assert_eq!(
        (twitch.expiry, twitch.emoticons),
        (Some((false, 7)), Some(true))
    );
    discord
        .modify_service(guild, &twitch.id, (true, 14), Some(false))
        .await
        .unwrap();
    discord.sync_service(guild, &twitch.id).await.unwrap();
    let now = &discord.guild_integrations(guild).await.unwrap()[2];
    assert_eq!((now.expiry, now.emoticons), (Some((true, 14)), Some(false)));
    assert!(now.synced > twitch.synced);
    let refused = discord
        .modify_service(guild, &twitch.id, (true, 2), None)
        .await;
    assert!(refused.is_err());

    assert!(discord.service_accounts().await.unwrap().is_empty());
    post_control(
        fixture.server,
        "/_control/connection",
        r#"{"type": "twitch", "id": "77", "name": "alice_live"}"#,
    );
    let accounts = discord.service_accounts().await.unwrap();
    assert_eq!(accounts[0].name, "alice_live");
    discord
        .connect_service(guild, "twitch", "77")
        .await
        .unwrap();
    let apps = discord.guild_integrations(guild).await.unwrap();
    assert!(apps.iter().any(|app| app.account == "77"));
    assert!(
        discord
            .connect_service(guild, "twitch", "77")
            .await
            .is_err()
    );

    let bot = apps.iter().find(|app| app.name == "Status Bot").unwrap();
    let (commands, rules) = discord.app_commands(guild, &bot.account).await.unwrap();
    assert!(
        commands
            .iter()
            .any(|(_, kind, name)| *kind == 1 && name == "ping")
    );
    assert_eq!(rules, json!([]));
    let ping = &commands[0].0;
    let wanted = json!([{"id": guild, "type": 1, "permission": false}]);
    discord
        .set_command_permissions(guild, &bot.account, ping, &wanted)
        .await
        .unwrap();
    let (_, rules) = discord.app_commands(guild, &bot.account).await.unwrap();
    assert_eq!(rules[0]["id"], json!(ping));
    assert_eq!(rules[0]["permissions"], wanted);
}
