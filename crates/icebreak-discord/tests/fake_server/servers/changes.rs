use super::*;

/// Changing "Server"'s profile in its settings as Discord's client does,
/// which Crew's Manage Server allows, and confirming with 2FA what Discord
/// holds back; part of [`talks_to_the_fake_server`], whose session it
/// shares. It puts "Server" and its members back after.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn changes_server_settings_as_discords_client_does() {
    let fixture = Fixture::start("changes_server_settings_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    use icebreak_discord_api::mfa::Method;
    use serde_json::json;
    let profile = discord.guild_profile(guild).await.unwrap();
    assert_eq!(
        (profile.name.as_str(), profile.description.as_str()),
        ("Server", "")
    );
    assert!(profile.icon.is_some());
    // The card of Bob's tag shows the same profile, with its counts. A
    // server that shows its profile only to its members is private, and one
    // Discord doesn't know is a failure, which isn't kept.
    let card = discord
        .tag_server(guild)
        .await
        .unwrap()
        .expect("its profile");
    assert_eq!(card.name, "Server");
    assert!(card.members.is_some_and(|members| members > 1));
    assert_eq!(card.online, Some(1));
    let private = discord.tag_server("1400000000000000990").await.unwrap();
    assert_eq!(private, None, "a private server");
    assert!(discord.tag_server("1400000000000000999").await.is_err());

    // Discord's own words for a field it refuses.
    let refused = discord
        .save_guild_profile(guild, &json!({"name": "S"}))
        .await
        .unwrap_err();
    assert_eq!(
        refused.to_string(),
        "Name: Must be between 2 and 100 in length."
    );
    let saved = discord
        .save_guild_profile(
            guild,
            &json!({"name": "Crew", "description": "Where we talk", "icon": null}),
        )
        .await
        .unwrap();
    assert_eq!(
        (saved.name.as_str(), saved.description.as_str(), saved.icon),
        ("Crew", "Where we talk", None)
    );
    snapshot_where(discord, |snapshot| {
        snapshot
            .servers
            .iter()
            .any(|known| known.id == guild && known.name == "Crew" && known.icon.is_none())
    })
    .await;
    // The tag's card asked a moment ago, and shows what it was told then.
    assert_eq!(
        discord
            .tag_server(guild)
            .await
            .unwrap()
            .map(|card| card.name),
        Some("Server".into())
    );

    // Once "Server" requires 2FA for moderation, a kick waits for her to
    // confirm, and goes again with the token; a wrong code leaves the
    // prompt open.
    post_control(
        server,
        "/_control/mfa",
        r#"{"methods": ["totp", "backup"]}"#,
    );
    let dave = "1400000000000000004";
    let mut live = discord.live();
    let required = |live: Live| match live {
        Live::MfaRequired { id, methods } => Some((id, methods)),
        _ => None,
    };
    let kick = tokio::spawn({
        let (discord, guild) = (discord.clone(), guild.to_owned());
        async move {
            discord
                .stepping_up(|| discord.kick(&guild, dave, "spam"))
                .await
        }
    });
    let (id, methods) = live_where(&mut live, required).await;
    assert_eq!(methods, [Method::Totp, Method::Backup]);
    let wrong = discord
        .finish_mfa(id, Method::Totp, "000000")
        .await
        .unwrap_err();
    assert_eq!(
        wrong.to_string(),
        "That didn't work. Check it and try again."
    );
    discord
        .finish_mfa(id, Method::Totp, "123456")
        .await
        .unwrap();
    kick.await.unwrap().unwrap();

    // Cancelling fails what waits.
    let save = tokio::spawn({
        let (discord, guild) = (discord.clone(), guild.to_owned());
        async move {
            let body = json!({"name": "Server"});
            discord
                .stepping_up(|| discord.save_guild_profile(&guild, &body))
                .await
        }
    });
    let (id, _) = live_where(&mut live, required).await;
    discord.cancel_mfa(id);
    assert_eq!(
        save.await.unwrap().unwrap_err().to_string(),
        "Two-factor authentication was cancelled."
    );
    let tried: serde_json::Value =
        serde_json::from_str(&control(server, "GET", "/_control/mfa", "")).unwrap();
    assert_eq!(
        tried,
        json!([{"mfa_type": "totp", "data": "000000"}, {"mfa_type": "totp", "data": "123456"}])
    );
    post_control(server, "/_control/mfa?off", "");

    // Engagement: the fields Discord's page sends, each as GUILD_UPDATE
    // brings it back.
    let settings = discord.guild_settings(guild).await.unwrap();
    assert_eq!(
        (
            settings.system_channel.as_deref(),
            settings.afk_timeout,
            settings.premium_tier
        ),
        (Some("1400000000000000102"), 300, 0)
    );
    let lounge = "1400000000000000103";
    let saved = discord
        .save_guild_settings(
            guild,
            &json!({"system_channel_flags": 5, "default_message_notifications": 0,
                "afk_channel_id": lounge, "afk_timeout": 900}),
        )
        .await
        .unwrap();
    assert_eq!(
        (
            saved.system_flags,
            saved.default_notifications,
            saved.afk_channel.as_deref(),
            saved.afk_timeout
        ),
        (5, 0, Some(lounge), 900)
    );
    live_where(&mut live, |live| match live {
        Live::ServerSettings {
            guild: changed,
            settings,
        } if changed == guild && settings.afk_timeout == 900 => Some(()),
        _ => None,
    })
    .await;

    // Boost Perks: a banner waits for level 2.
    let dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    assert!(
        discord
            .save_guild_settings(guild, &json!({"banner": dot}))
            .await
            .is_err()
    );
    post_control(server, "/_control/guild", r#"{"premium_tier": 2}"#);
    let saved = discord
        .save_guild_settings(
            guild,
            &json!({"banner": dot, "premium_progress_bar_enabled": true}),
        )
        .await
        .unwrap();
    let banner = saved.banner.expect("a banner at level 2");
    assert!(banner.contains(&format!("/banners/{guild}/")));
    assert!(saved.progress_bar);
    snapshot_where(discord, |snapshot| {
        snapshot
            .servers
            .iter()
            .any(|known| known.id == guild && known.banner.is_some())
    })
    .await;

    post_control(server, "/_control/guild-reset", "");
    post_control(server, "/_control/members-reset", "");
    snapshot_where(discord, |snapshot| {
        snapshot
            .servers
            .iter()
            .any(|known| known.id == guild && known.name == "Server")
    })
    .await;
}

/// Making, changing, moving and deleting a role in "Server"'s Roles as
/// Discord's client does, below Staff, her highest; part of
/// [`talks_to_the_fake_server`], whose session it shares. It puts the roles
/// and members back after.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn changes_roles_as_discords_client_does() {
    let fixture = Fixture::start("changes_roles_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    use serde_json::json;
    let (staff, leads, crew, bots, mods) = (
        "1400000000000000114",
        "1400000000000000113",
        "1400000000000000112",
        "1400000000000000111",
        "1400000000000000110",
    );
    let (alice, dave) = ("1400000000000000001", "1400000000000000004");
    let names = |roles: &[icebreak_discord_proto::server_settings::Role]| -> Vec<String> {
        roles.iter().map(|role| role.name.clone()).collect()
    };
    let page = discord.roles_page(guild).await.unwrap();
    assert_eq!(
        names(&page.roles),
        ["Leads", "Staff", "Crew", "Bots", "Mods", "@everyone"]
    );
    assert_eq!(page.counts.get(staff), Some(&1));

    // A new role starts at the bottom, above @everyone.
    let mut live = discord.live();
    let body = json!({"name": "new role", "color": 0,
        "colors": {"primary_color": 0, "secondary_color": null, "tertiary_color": null},
        "permissions": "0"});
    let made = discord.create_role(guild, &body).await.unwrap();
    live_where(&mut live, |live| match live {
        Live::ServerRole { role, .. } if role.id == made => Some(()),
        _ => None,
    })
    .await;

    // Saving moves it first, then changes it whole, permissions as a
    // decimal string; a permission she doesn't hold is refused.
    let positions = [
        (made.clone(), 3),
        (bots.to_owned(), 2),
        (mods.to_owned(), 1),
    ];
    let role = json!({"name": "Helpers", "permissions": "1024", "color": 3447003,
        "colors": {"primary_color": 3447003, "secondary_color": null, "tertiary_color": null},
        "hoist": true, "mentionable": false, "unicode_emoji": null});
    discord
        .save_roles(guild, &positions, Some((&made, &role)))
        .await
        .unwrap();
    let page = discord.roles_page(guild).await.unwrap();
    assert_eq!(
        names(&page.roles),
        [
            "Leads",
            "Staff",
            "Crew",
            "Helpers",
            "Bots",
            "Mods",
            "@everyone"
        ]
    );
    let helpers = page.roles.iter().find(|known| known.id == made).unwrap();
    assert_eq!(
        (helpers.permissions, helpers.color, helpers.hoist),
        (1024, 3447003, true)
    );
    let admin = json!({"permissions": "8"});
    assert!(
        discord
            .save_roles(guild, &[], Some((&made, &admin)))
            .await
            .is_err()
    );
    // Leads, above her, stays put; listing it where it is goes.
    assert!(
        discord
            .save_roles(guild, &[(leads.to_owned(), 1)], None)
            .await
            .is_err()
    );
    discord
        .save_roles(guild, &[(leads.to_owned(), 6), (crew.to_owned(), 4)], None)
        .await
        .unwrap();

    // Members: Staff's are hers to see, Helpers' to change.
    assert_eq!(discord.role_members(guild, staff).await.unwrap(), [alice]);
    discord
        .add_role_members(guild, &made, &[dave.to_owned()])
        .await
        .unwrap();
    assert_eq!(discord.role_members(guild, &made).await.unwrap(), [dave]);
    assert_eq!(
        discord.role_member_counts(guild).await.unwrap().get(&made),
        Some(&1)
    );
    discord
        .remove_role_member(guild, &made, dave)
        .await
        .unwrap();
    assert!(discord.role_members(guild, &made).await.unwrap().is_empty());

    discord.delete_role(guild, &made).await.unwrap();
    live_where(&mut live, |live| match live {
        Live::ServerRoleDeleted { role, .. } if role == made => Some(()),
        _ => None,
    })
    .await;
    post_control(server, "/_control/roles-reset", "");
    post_control(server, "/_control/members-reset", "");
}

/// Changing #general's overwrites as Channel Permissions does: one at a
/// time, taking one off, and syncing with the category; part of
/// [`talks_to_the_fake_server`], whose session it shares. It puts the
/// channels' overwrites back after.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn changes_channel_permissions_as_discords_client_does() {
    let fixture = Fixture::start("changes_channel_permissions_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    use icebreak_discord_proto::ready::{Overwrite, permission};
    let (general, crew) = ("1400000000000000102", "1400000000000000112");
    let overwrites = |known: &icebreak_discord_api::service::Snapshot| -> Option<Vec<Overwrite>> {
        let server = known.servers.iter().find(|server| server.id == guild)?;
        Some(server.channel(general)?.overwrites.to_vec())
    };
    let allowed = Overwrite {
        id: crew.into(),
        member: false,
        allow: permission::VIEW_CHANNEL,
        deny: permission::SEND_MESSAGES,
    };
    discord
        .put_overwrites(general, std::slice::from_ref(&allowed))
        .await
        .unwrap();
    snapshot_where(discord, |known| {
        overwrites(known) == Some(vec![allowed.clone()])
    })
    .await;

    // Only what she holds herself, as Discord checks.
    let webhooks = Overwrite {
        allow: permission::MANAGE_WEBHOOKS,
        ..allowed.clone()
    };
    assert!(discord.put_overwrites(general, &[webhooks]).await.is_err());

    discord.delete_overwrite(general, crew).await.unwrap();
    snapshot_where(discord, |known| overwrites(known) == Some(vec![])).await;
    let everyone = Overwrite {
        id: guild.into(),
        member: false,
        allow: 0,
        deny: 0,
    };
    discord
        .sync_overwrites(general, std::slice::from_ref(&everyone))
        .await
        .unwrap();
    snapshot_where(discord, |known| {
        overwrites(known) == Some(vec![everyone.clone()])
    })
    .await;

    // An empty body takes every channel's overwrites off.
    post_control(server, "/_control/hide-from-bots", "");
    snapshot_where(discord, |known| overwrites(known) == Some(vec![])).await;
}
