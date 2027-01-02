use super::*;
use serde_json::json;

/// Access, AutoMod, Community and Server Template in Server Settings.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn manages_automod_rules_and_the_template() {
    let fixture = Fixture::start("manages_automod_rules_and_the_template").await;
    let (discord, guild) = (&fixture.discord, fixture.guild.as_str());

    let rules = discord.automod_rules(guild).await.unwrap();
    assert_eq!(rules.as_array().unwrap().len(), 2);
    let body = json!({
        "name": "Block Suspected Spam Content", "event_type": 1, "trigger_type": 3,
        "trigger_metadata": {}, "actions": [{"type": 1, "metadata": {}}], "enabled": true,
    });
    let made = discord.save_automod_rule(guild, None, &body).await.unwrap();
    let id = made["id"].as_str().unwrap();
    assert!(
        discord.save_automod_rule(guild, None, &body).await.is_err(),
        "a server has one rule of spam"
    );
    let off = discord
        .save_automod_rule(guild, Some(id), &json!({"enabled": false}))
        .await
        .unwrap();
    assert_eq!(
        (&off["enabled"], &off["name"]),
        (&json!(false), &made["name"])
    );
    let long = json!({"trigger_metadata": {"keyword_filter": ["x".repeat(61)]}});
    let words = rules[1]["id"].as_str().unwrap();
    assert!(
        discord
            .save_automod_rule(guild, Some(words), &long)
            .await
            .is_err()
    );
    discord.delete_automod_rule(guild, id).await.unwrap();
    assert!(discord.delete_automod_rule(guild, id).await.is_err());

    assert!(discord.guild_templates(guild).await.unwrap().is_empty());
    let made = discord
        .create_guild_template(guild, "Club", "For clubs")
        .await
        .unwrap();
    assert!(!made.is_dirty);
    post_control(fixture.server, "/_control/template-dirty", "");
    assert!(discord.guild_templates(guild).await.unwrap()[0].is_dirty);
    let synced = discord
        .sync_guild_template(guild, &made.code)
        .await
        .unwrap();
    assert!(!synced.is_dirty);
    discord
        .delete_guild_template(guild, &made.code)
        .await
        .unwrap();
    assert!(discord.guild_templates(guild).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn manages_access_and_community() {
    let fixture = Fixture::start("manages_access_and_community").await;
    let (discord, guild) = (&fixture.discord, fixture.guild.as_str());

    // The rules, keeping the form's own title.
    let rules = ["Be kind".to_owned(), "No spam".to_owned()];
    discord.save_rules(guild, true, &rules).await.unwrap();
    discord.set_visibility(guild, 3).await.unwrap();
    let parts = discord.access(guild).await.unwrap();
    assert_eq!(parts.profile["visibility"], 3);
    assert_eq!(parts.form["form_fields"][0]["values"], json!(rules));
    assert_eq!(
        parts.form["form_fields"][0]["label"],
        "Read and agree to the server rules"
    );
    let gate = json!("MEMBER_VERIFICATION_GATE_ENABLED");
    let on = |guild: &serde_json::Value, name: &serde_json::Value| {
        guild["features"].as_array().unwrap().contains(name)
    };
    assert!(on(&parts.guild, &gate));
    assert!(
        parts.discovery.is_none(),
        "only asked of a Community server"
    );

    // Community takes Administrator.
    let setup = json!({"rules_channel_id": "1", "public_updates_channel_id": "1",
        "verification_level": 1, "explicit_content_filter": 2});
    let enable = || discord.save_guild_features(guild, setup.clone(), &["COMMUNITY"], &[]);
    assert!(enable().await.is_err());
    post_control(
        fixture.server,
        "/_control/guild",
        r#"{"owner": "1400000000000000001"}"#,
    );
    let settings = enable().await.unwrap();
    assert!(on(&settings, &json!("COMMUNITY")) && on(&settings, &gate));
    assert!(settings["rules_channel_id"].as_str().unwrap().len() > 1);
    let parts = discord.access(guild).await.unwrap();
    assert_eq!(parts.discovery.unwrap()["minimum_size"], 1000);
    let settings = discord
        .save_guild_features(
            guild,
            json!({"owner_configured_content_level": 3}),
            &[],
            &["COMMUNITY", "DISCOVERABLE"],
        )
        .await
        .unwrap();
    assert!(!on(&settings, &json!("COMMUNITY")) && on(&settings, &gate));
    assert_eq!(settings["owner_configured_content_level"], 3);
}
