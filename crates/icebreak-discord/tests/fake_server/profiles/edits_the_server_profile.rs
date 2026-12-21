use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn edits_the_server_profile() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        ..
    } = Fixture::start("edits_the_server_profile").await;
    let me = snapshot.user_id.clone().unwrap();
    // Her per-server profile: a nickname and pronouns anyone may set, the
    // rest only with Nitro. Her server avatar comes back with
    // GUILD_MEMBER_UPDATE; her banner, bio and pronouns with her profile.
    let own = discord.own_profile(Some(&guild)).await.unwrap();
    assert_eq!(
        (own.name.as_str(), own.avatar.as_deref(), own.bio.as_str()),
        ("", None, "")
    );
    assert_eq!(own.fallback.name, "Alice");
    let none = serde_json::json!({});
    discord
        .save_server_profile(
            &guild,
            &serde_json::json!({"nick": "Ally"}),
            &serde_json::json!({"pronouns": "she/her"}),
        )
        .await
        .unwrap();
    let bio = serde_json::json!({"bio": "Here for #general."});
    assert!(
        discord
            .save_server_profile(&guild, &none, &bio)
            .await
            .is_err(),
        "a server bio takes Nitro"
    );
    post_control(server, "/_control/nitro", "");
    snapshot_where(&discord, |snapshot| {
        snapshot
            .account
            .as_ref()
            .is_some_and(|account| account.premium_type == 2)
    })
    .await;
    let dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    discord
        .save_server_profile(
            &guild,
            &serde_json::json!({"avatar": dot}),
            &serde_json::json!({"banner": dot, "bio": "Here for #general."}),
        )
        .await
        .unwrap();
    until("her server avatar shows", || {
        discord
            .avatar(Some(&guild), &me)
            .contains(&format!("/guilds/{guild}/users/{me}/avatars/"))
    })
    .await;
    let own = discord.own_profile(Some(&guild)).await.unwrap();
    assert_eq!(own.name, "Ally");
    assert_eq!(own.pronouns, "she/her");
    assert_eq!(own.bio, "Here for #general.");
    assert!(
        own.banner
            .as_deref()
            .is_some_and(|banner| banner.contains("/banners/"))
    );
    let card = discord.profile(&guild, &me, |_| {}).await.unwrap();
    assert_eq!(card.bio.as_deref(), Some("Here for #general."));
    assert_eq!(card.pronouns.as_deref(), Some("she/her"));
    // Empty texts and no pictures go by her main profile again.
    discord
        .save_server_profile(
            &guild,
            &serde_json::json!({"nick": "", "avatar": null}),
            &serde_json::json!({"banner": null, "bio": "", "pronouns": ""}),
        )
        .await
        .unwrap();
    let own = discord.own_profile(Some(&guild)).await.unwrap();
    assert_eq!(
        (own.name, own.pronouns, own.bio, own.avatar, own.banner),
        (String::new(), String::new(), String::new(), None, None)
    );
    post_control(server, "/_control/nitro?off", "");
    snapshot_where(&discord, |snapshot| {
        snapshot
            .account
            .as_ref()
            .is_some_and(|account| account.premium_type == 0)
    })
    .await;
}

/// Editing her main profile as Discord's client does, then putting it
/// back; part of [`talks_to_the_fake_server`], whose session it shares.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn edits_the_main_profile_as_discords_client_does() {
    let fixture = Fixture::start("edits_the_main_profile_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let own = discord.own_profile(None).await.unwrap();
    assert_eq!(
        (own.name.as_str(), own.bio.as_str(), own.accent),
        ("Alice", "", None)
    );
    assert!(own.avatar.is_some());
    assert_eq!(own.fallback.name, "alice", "her username");
    let dot = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    discord
        .save_main_profile(
            &serde_json::json!({"global_name": "Ally", "avatar": dot}),
            &serde_json::json!({"bio": "Hi, I'm **Ally**", "pronouns": "she/her", "accent_color": 0x5865f2}),
            None,
        )
        .await
        .unwrap();
    // USER_UPDATE renames the account and gives it the new avatar.
    let renamed = |name: &'static str| {
        move |snapshot: &Snapshot| {
            snapshot
                .account
                .as_ref()
                .is_some_and(|account| account.name == name)
        }
    };
    let snapshot = snapshot_where(discord, renamed("Ally")).await;
    assert!(!snapshot.account.as_ref().unwrap().avatar.contains("alice1"));
    let own = discord.own_profile(None).await.unwrap();
    assert_eq!(own.name, "Ally");
    assert_eq!(own.bio, "Hi, I'm **Ally**");
    assert_eq!(own.pronouns, "she/her");
    assert_eq!(own.accent, Some(0x5865f2));
    // The editor's answer is kept for the account's card: it comes fresh,
    // with no second request and nothing older shown first.
    let me = discord.snapshots().borrow().user_id.clone().unwrap();
    let (_, card) = discord.own_profile_and_card(None).await.unwrap();
    assert_eq!(card.map(|card| card.name), Some("Ally".into()));
    let card = discord
        .profile(icebreak_discord_proto::ready::PRIVATE, &me, |_| {
            panic!("a fresh profile shows nothing kept from before")
        })
        .await
        .unwrap();
    assert_eq!(card.bio.as_deref(), Some("Hi, I'm **Ally**"));
    assert!(
        discord
            .save_main_profile(
                &serde_json::json!({}),
                &serde_json::json!({"banner": dot}),
                None,
            )
            .await
            .is_err(),
        "a banner takes Nitro"
    );
    // An empty display name goes by her username; no avatar, Discord's
    // default.
    discord
        .save_main_profile(
            &serde_json::json!({"global_name": "", "avatar": null}),
            &serde_json::json!({"accent_color": null}),
            None,
        )
        .await
        .unwrap();
    let snapshot = snapshot_where(discord, renamed("alice")).await;
    assert!(
        snapshot
            .account
            .as_ref()
            .unwrap()
            .avatar
            .contains("/embed/avatars/")
    );
    let own = discord.own_profile(None).await.unwrap();
    assert_eq!(
        (own.name.as_str(), own.avatar, own.accent),
        ("", None, None)
    );
    // The server tag she wears goes to its own endpoint, and shows in the
    // profile fetched next; none takes it off.
    let empty = serde_json::json!({});
    let me = discord.snapshots().borrow().user_id.clone().unwrap();
    let tag = async || {
        discord
            .profile(icebreak_discord_proto::ready::PRIVATE, &me, |_| {})
            .await
            .unwrap()
            .tag
            .map(|tag| tag.text)
    };
    discord
        .save_main_profile(&empty, &empty, Some(Some(&fixture.guild)))
        .await
        .unwrap();
    assert_eq!(tag().await.as_deref(), Some("CREW"));
    discord
        .save_main_profile(&empty, &empty, Some(None))
        .await
        .unwrap();
    assert_eq!(tag().await, None);
    post_control(server, "/_control/profile-reset", "");
    snapshot_where(discord, renamed("Alice")).await;
}

/// Changing her username as Discord's client does: a wrong password or a
/// taken name is refused in Discord's words and changes nothing, and a free
/// one is hers, the account's snapshot following.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn changes_the_username_with_the_password() {
    let fixture = Fixture::start("changes_the_username_with_the_password").await;
    let discord = &fixture.discord;
    let wrong = discord
        .change_username("alice_2", "wrong")
        .await
        .unwrap_err();
    assert_eq!(wrong.to_string(), "Password: Password does not match.");
    let taken = discord.change_username("bob", "hunter2").await.unwrap_err();
    assert_eq!(taken.to_string(), "Username: Username is unavailable.");
    let username = |name: &'static str| {
        move |snapshot: &Snapshot| {
            snapshot
                .account
                .as_ref()
                .is_some_and(|account| account.username == name)
        }
    };
    snapshot_where(discord, username("alice")).await;
    let changed = discord.change_username("alice_2", "hunter2").await.unwrap();
    assert_eq!(changed, "alice_2");
    snapshot_where(discord, username("alice_2")).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn lists_and_changes_connected_apps() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("connected_apps").await;
    let (accounts, apps) = discord.connected_apps().await.unwrap();
    let kinds: Vec<&str> = accounts
        .iter()
        .map(|account| account.kind.as_str())
        .collect();
    assert_eq!(kinds, ["github", "steam"]);
    assert!(!accounts[0].on_profile && accounts[1].on_profile && accounts[1].show_activity);
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].name, "Bloxlink");
    assert_eq!(apps[0].authorized_ms, 1_795_305_600_000);
    assert_eq!(apps[0].permissions.len(), 2);

    let before = discord.snapshots().borrow().connections_changed;
    let github = discord
        .set_connection("github", "alice-gh", Some(true), None)
        .await
        .unwrap();
    assert!(github.on_profile);
    // Discord says the links changed, which the snapshot counts.
    snapshot_where(&discord, |snapshot| snapshot.connections_changed > before).await;
    discord
        .remove_connection("steam", "76561198000000001")
        .await
        .unwrap();
    let url = discord.authorize_connection("twitch").await.unwrap();
    assert_eq!(url, "https://auth.example/twitch?state=fake-state");
    discord.deauthorize(&apps[0].id).await.unwrap();

    let (accounts, apps) = discord.connected_apps().await.unwrap();
    assert_eq!(accounts.len(), 1);
    assert!(accounts[0].on_profile);
    assert!(apps.is_empty());
    let changes: serde_json::Value =
        serde_json::from_str(&control(server, "GET", "/_control/connection-changes", "")).unwrap();
    assert_eq!(changes[0]["method"], "PATCH");
    assert_eq!(changes[0]["body"], serde_json::json!({"visibility": true}));
    assert_eq!(changes[1]["method"], "DELETE");
    assert_eq!(
        changes[1]["path"],
        "/users/@me/connections/steam/76561198000000001"
    );
    assert_eq!(changes[2]["method"], "DELETE");
}
