use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn manages_channels_and_categories() {
    let Fixture {
        _fake,
        discord,
        guild,
        ..
    } = Fixture::start("manages_channels_and_categories").await;
    // Channels and categories, which her Crew role may manage: one made
    // shows once its CHANNEL_CREATE comes, with Discord's name for it.
    use icebreak_discord_api::service::ChannelSettings;
    let named = |name: &str| ChannelSettings {
        name: name.into(),
        ..Default::default()
    };
    let shelf = discord
        .create_channel(&guild, 4, None, None, &named("Shelf"))
        .await
        .unwrap();
    let plans = discord
        .create_channel(
            &guild,
            0,
            Some(&shelf),
            None,
            &ChannelSettings {
                topic: "What's next".into(),
                slowmode: 30,
                ..named("Plans For Later")
            },
        )
        .await
        .unwrap();
    let snapshot = snapshot_where(&discord, |snapshot| {
        snapshot.servers[0]
            .text_channels
            .iter()
            .any(|channel| channel.id == plans)
    })
    .await;
    let listed = &snapshot.servers[0];
    assert_eq!(listed.categories[&shelf].name, "Shelf");
    let made = listed
        .text_channels
        .iter()
        .find(|channel| channel.id == plans)
        .unwrap();
    assert_eq!(made.name, "plans-for-later");
    assert_eq!(made.parent.as_deref(), Some(shelf.as_str()));
    let settings = discord.channel_settings(&plans).await.unwrap();
    assert_eq!(
        (settings.topic.as_str(), settings.slowmode, settings.nsfw),
        ("What's next", 30, false)
    );

    // Changing it, as its settings do, and copying it, as Duplicate Channel
    // does, with its category and settings.
    discord
        .edit_channel(
            &plans,
            true,
            &ChannelSettings {
                name: "plans".into(),
                topic: "Soon".into(),
                slowmode: 0,
                nsfw: true,
                ..Default::default()
            },
            false,
        )
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot.servers[0]
            .text_channels
            .iter()
            .any(|channel| channel.id == plans && channel.name == "plans")
    })
    .await;
    let copy = discord
        .create_channel(&guild, 0, None, Some(&plans), &named("plans-copy"))
        .await
        .unwrap();
    let copied = discord.channel_settings(&copy).await.unwrap();
    assert_eq!(
        (copied.name.as_str(), copied.topic.as_str(), copied.nsfw),
        ("plans-copy", "Soon", true)
    );
    let snapshot = snapshot_where(&discord, |snapshot| {
        snapshot.servers[0]
            .text_channels
            .iter()
            .any(|channel| channel.id == copy)
    })
    .await;
    assert_eq!(
        snapshot.servers[0]
            .text_channels
            .iter()
            .find(|channel| channel.id == copy)
            .unwrap()
            .parent
            .as_deref(),
        Some(shelf.as_str())
    );

    // A private forum: what it's made with keeps @everyone out.
    let forum = discord
        .create_channel(
            &guild,
            15,
            Some(&shelf),
            None,
            &ChannelSettings {
                overwrites: vec![icebreak_discord_proto::ready::Overwrite {
                    id: guild.clone(),
                    member: false,
                    allow: 0,
                    deny: 1 << 10,
                }],
                ..named("Help Desk")
            },
        )
        .await
        .unwrap();
    let snapshot = snapshot_where(&discord, |snapshot| {
        let channels = &snapshot.servers[0].text_channels;
        channels.iter().any(|channel| channel.id == forum)
    })
    .await;
    let made = snapshot.servers[0].channel(&forum).unwrap();
    assert_eq!(made.name, "help-desk");
    let kept = &made.overwrites;
    assert_eq!((kept.len(), kept[0].deny), (1, 1 << 10));
    discord.delete_channel(&forum).await.unwrap();

    let lounge = discord
        .create_channel(&guild, 2, None, None, &named("Region test"))
        .await
        .unwrap();
    let regions = discord.voice_regions(Some(&guild)).await.unwrap();
    assert!(regions.iter().any(|region| region.id == "us-east"));
    let mut voice = discord.channel_settings(&lounge).await.unwrap();
    assert_eq!(voice.rtc_region, None);
    voice.rtc_region = Some("us-east".into());
    discord
        .edit_channel(&lounge, false, &voice, true)
        .await
        .unwrap();
    assert_eq!(
        discord
            .channel_settings(&lounge)
            .await
            .unwrap()
            .rtc_region
            .as_deref(),
        Some("us-east")
    );
    voice.rtc_region = None;
    discord
        .edit_channel(&lounge, false, &voice, true)
        .await
        .unwrap();
    assert_eq!(
        discord.channel_settings(&lounge).await.unwrap().rtc_region,
        None
    );
    discord.delete_channel(&lounge).await.unwrap();

    // Deleting a category leaves its channels outside any; then they go too.
    discord.delete_channel(&shelf).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        let listed = &snapshot.servers[0];
        !listed.categories.contains_key(&shelf)
            && listed
                .text_channels
                .iter()
                .filter(|channel| channel.id == plans || channel.id == copy)
                .all(|channel| channel.parent.is_none())
    })
    .await;
    discord.delete_channel(&plans).await.unwrap();
    discord.delete_channel(&copy).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        !snapshot.servers[0]
            .text_channels
            .iter()
            .any(|channel| channel.id == plans || channel.id == copy)
    })
    .await;
    assert!(
        discord
            .create_channel(&guild, 0, None, None, &named(""))
            .await
            .is_err()
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn acts_from_a_members_menu() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        general,
        bob,
        ..
    } = Fixture::start("acts_from_a_members_menu").await;
    let me = snapshot.user_id.clone().unwrap();
    // A member's menu. Alice is Staff: she renames herself, and Dave, who
    // has no role, but not Carol, a Lead above her. Each change comes back
    // as GUILD_MEMBER_UPDATE, and the member list follows.
    let (carol, dave) = ("1400000000000000003", "1400000000000000004");
    let mods = "1400000000000000110";
    let mut members = discord.live();
    discord.view(&guild, Some(&general));
    let listed = |live: Live,
                  check: &dyn Fn(
        Option<&icebreak_discord_proto::member_list::ListedMember>,
    ) -> bool| {
        let Live::Members {
            channel, members, ..
        } = live
        else {
            return None;
        };
        (channel == general && check(members.iter().find(|member| member.user_id == dave)))
            .then_some(())
    };
    discord.set_member_nick(&guild, &me, "Ally").await.unwrap();
    discord
        .set_member_nick(&guild, dave, "Davey")
        .await
        .unwrap();
    assert!(discord.set_member_nick(&guild, carol, "Caz").await.is_err());
    live_where(&mut members, |live| {
        listed(live, &|dave| dave.is_some_and(|dave| dave.name == "Davey"))
    })
    .await;
    assert_eq!(discord.name(&guild, &me).as_deref(), Some("Ally"));

    // Roles below hers she gives and takes; Dave moves under Mods and
    // takes its colour.
    discord.member_role(&guild, dave, mods, true).await.unwrap();
    live_where(&mut members, |live| {
        listed(live, &|dave| {
            dave.is_some_and(|dave| {
                dave.group.starts_with("Mods")
                    && dave.color == Some(3447003)
                    && dave.roles.contains(&mods.to_owned())
            })
        })
    })
    .await;
    for above in ["1400000000000000113", "1400000000000000114"] {
        assert!(
            discord
                .member_role(&guild, dave, above, true)
                .await
                .is_err(),
            "{above}"
        );
    }
    discord
        .member_role(&guild, dave, mods, false)
        .await
        .unwrap();
    live_where(&mut members, |live| {
        listed(live, &|dave| {
            dave.is_some_and(|dave| !dave.group.starts_with("Mods"))
        })
    })
    .await;

    // A timeout, with its reason in the audit log, and its end.
    let soon = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
        + 60_000;
    discord
        .time_out(&guild, dave, Some(soon), "spam, ☕")
        .await
        .unwrap();
    live_where(&mut members, |live| {
        listed(live, &|dave| {
            dave.is_some_and(|dave| dave.timed_out_until.is_some())
        })
    })
    .await;
    assert!(
        discord
            .time_out(&guild, carol, Some(soon), "")
            .await
            .is_err()
    );
    discord.time_out(&guild, dave, None, "").await.unwrap();
    live_where(&mut members, |live| {
        listed(live, &|dave| {
            dave.is_some_and(|dave| dave.timed_out_until.is_none())
        })
    })
    .await;

    // A kick and a ban take him off the list; the owner can't be.
    assert!(discord.kick(&guild, &bob, "").await.is_err());
    discord.kick(&guild, dave, "").await.unwrap();
    live_where(&mut members, |live| listed(live, &|dave| dave.is_none())).await;
    post_control(server, "/_control/members-reset", "");
    live_where(&mut members, |live| listed(live, &|dave| dave.is_some())).await;
    discord.ban(&guild, dave, 3600, "raids").await.unwrap();
    live_where(&mut members, |live| listed(live, &|dave| dave.is_none())).await;
    let audit: serde_json::Value =
        serde_json::from_str(&super::control(server, "GET", "/_control/audit-log", "")).unwrap();
    assert_eq!(
        audit,
        serde_json::json!([
            {"action": "timeout", "user": dave, "reason": "spam, ☕"},
            {"action": "timeout-removed", "user": dave, "reason": null},
            {"action": "kick", "user": dave, "reason": null},
            {"action": "ban", "user": dave, "reason": "raids"},
        ])
    );
    post_control(server, "/_control/members-reset", "");
    live_where(&mut members, |live| listed(live, &|dave| dave.is_some())).await;
    assert_eq!(discord.name(&guild, &me).as_deref(), Some("Alice"));
}
