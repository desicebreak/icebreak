use super::*;

/// A server's tag and custom invite link, changed as Server Tag and Boost
/// Perks change them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn changes_a_servers_tag_and_custom_link() {
    use serde_json::json;
    let fixture = Fixture::start("changes_a_servers_tag_and_custom_link").await;
    let discord = &fixture.discord;
    let guild = fixture.guild.as_str();
    let was = discord.guild_tag(guild).await.unwrap();
    assert_eq!(
        (was.tag.as_str(), was.badge, was.private),
        ("BOB", 0, false)
    );
    assert_eq!((was.primary, was.secondary), (0xff0000, 0x800000));

    // Without the boosts for them, neither.
    let moon =
        json!({"badge": 4, "badge_color_primary": "#91a7ff", "badge_color_secondary": "#4457c4"});
    assert!(discord.save_guild_tag(guild, &moon).await.is_err());
    assert!(discord.save_vanity(guild, Some("crew")).await.is_err());

    post_control(
        fixture.server,
        "/_control/guild",
        r#"{"premium_tier": 3, "features": ["GUILD_TAGS"]}"#,
    );
    let saved = discord.save_guild_tag(guild, &moon).await.unwrap();
    assert_eq!((saved.tag.as_str(), saved.badge), ("BOB", 4));
    assert_eq!((saved.primary, saved.secondary), (0x91a7ff, 0x4457c4));
    assert_ne!(saved.picture, was.picture);
    let cat =
        json!({"badge": 25, "badge_color_primary": "#91a7ff", "badge_color_secondary": "#4457c4"});
    assert!(
        discord.save_guild_tag(guild, &cat).await.is_err(),
        "a pack's badge takes its pack"
    );

    discord.save_vanity(guild, Some("crew")).await.unwrap();
    let settings = discord.guild_settings(guild).await.unwrap();
    assert_eq!(settings.vanity.as_deref(), Some("crew"));
    assert!(discord.save_vanity(guild, Some("taken")).await.is_err());
    discord.save_vanity(guild, None).await.unwrap();
    let settings = discord.guild_settings(guild).await.unwrap();
    assert_eq!(settings.vanity, None);
}
