use super::*;

/// Server Profile's banner, traits, games and visibility, the games its
/// members play and those found by name, and Engagement's Activity Feed and
/// widget, each as GUILD_UPDATE or the answer brings it back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn server_profile_lists_games_and_the_widget_turns_on() {
    use serde_json::json;
    let fixture =
        Fixture::start_with_games("server_profile_lists_games_and_the_widget_turns_on").await;
    let (discord, guild) = (&fixture.discord, fixture.guild.as_str());
    let profile = discord.guild_profile(guild).await.unwrap();
    assert_eq!((profile.banner, profile.visibility), (None, 1));
    assert!(profile.members > 1 && profile.traits.is_empty());

    let top = discord.top_games(guild).await.unwrap();
    assert_eq!(top.len(), 20);
    // More than one answer names.
    let mut ids = top.clone();
    ids.extend(top.iter().take(6).cloned());
    let games = discord.games(&ids).await.unwrap();
    assert_eq!(games.len(), 26);
    assert_eq!(
        (&games[0].id, games[0].name.as_str()),
        (&top[0], "Factorio")
    );
    assert!(games[0].cover.as_deref().unwrap().contains("/app-icons/"));

    // The kept list's at once, then what only Discord knows under it, then
    // the covers.
    let search = async |query: &str| {
        let lists = std::sync::Mutex::new(vec![]);
        let show = |games, whole| lists.lock().unwrap().push((games, whole));
        discord.search_games(query, show).await.unwrap();
        lists.into_inner().unwrap()
    };
    fn names(list: &[icebreak_discord_proto::server_settings::ServerGame]) -> Vec<&str> {
        list.iter().map(|game| game.name.as_str()).collect()
    }
    let lists = search("Mini").await;
    assert_eq!(names(&lists[0].0), ["Mini Metro"]);
    assert!(!lists[0].1);
    let found = &lists.last().unwrap().0;
    assert_eq!(names(found), ["Mini Metro", "Mini Kart Cup"]);
    assert!(found[1].cover.as_deref().unwrap().contains("gamecoverkart"));
    // Discord's search fails here, and the kept list's stands.
    let lists = search("stardew").await;
    assert_eq!(names(&lists.last().unwrap().0), ["Stardew Valley"]);
    assert!(search("no such game").await.last().unwrap().0.is_empty());

    let bug = json!({"emoji_id": null, "emoji_name": "🐛", "emoji_animated": false,
        "label": "Bugs", "position": 0});
    let saved = discord
        .save_guild_profile(
            guild,
            &json!({"brand_color_primary": "#ff1c90", "traits": [bug],
                "game_application_ids": [found[0].id], "visibility": 2}),
        )
        .await
        .unwrap();
    assert_eq!((saved.banner, saved.visibility), (Some(0xff1c90), 2));
    assert_eq!(saved.traits, [(Some("🐛".to_owned()), "Bugs".to_owned())]);
    assert_eq!(saved.games, [found[0].id.clone()]);

    let settings = discord.guild_settings(guild).await.unwrap();
    assert_eq!(settings.widget, Some((false, None)));
    let general = "1400000000000000102";
    let widget = discord
        .save_widget(guild, &json!({"enabled": true, "channel_id": general}))
        .await
        .unwrap();
    assert_eq!(widget, (true, Some(general.to_owned())));
    // Its image is anyone's to fetch, in each of Discord's styles.
    let mut images = vec![];
    for style in ["shield", "banner1", "banner2", "banner3", "banner4"] {
        let address = format!("{}.png?style={style}", settings.widget_address);
        images.push(discord.download_now(&address, 1 << 20).await.unwrap());
    }
    images.dedup();
    assert_eq!(images.len(), 5, "one for each");
    let settings = discord
        .save_guild_settings(
            guild,
            &json!({"features": ["ACTIVITY_FEED_DISABLED_BY_USER"]}),
        )
        .await
        .unwrap();
    assert!(settings.has("ACTIVITY_FEED_DISABLED_BY_USER"));
    assert_eq!(settings.widget, Some(widget));
}
