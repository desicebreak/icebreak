//! Servers: channels, notifications, settings, roles, moderation and members.

use super::*;

mod changes;
mod manages_a_server;
mod manages_channels_and;
mod moderates_as_discords;
mod people_and_integrations;
mod profile_and_widget;
mod tags;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn changes_notification_settings() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("changes_notification_settings").await;
    // The server's and #general's notification settings, as Discord
    // confirms them: a channel's mute keeps its level, and the server's
    // switches are its own.
    let ours = |snapshot: &Snapshot| {
        snapshot
            .servers
            .iter()
            .find(|server| server.id == guild)
            .cloned()
            .unwrap()
    };
    let change = |channel: Option<&'static str>, change| {
        let (discord, guild, general) = (discord.clone(), guild.clone(), general.clone());
        async move {
            let channel = channel.map(|_| general.as_str());
            discord
                .change_notifications(&guild, channel, change)
                .await
                .unwrap();
        }
    };
    let here = Some("general");
    change(
        here,
        Change::Mute {
            muted: true,
            seconds: Some(3600),
        },
    )
    .await;
    change(here, Change::Level(Some(Level::Nothing))).await;
    change(None, Change::HideMutedChannels(true)).await;
    change(None, Change::Level(Some(Level::All))).await;
    let muted = snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        server.marks.notifications.hide_muted_channels
            && server.marks.notifications.level == Some(Level::All)
            && server.text_channels().next().unwrap().marks.muted
            && server.marks.notifications.of(&general).level == Some(Level::Nothing)
    })
    .await;
    let own = ours(&muted).marks.notifications.of(&general);
    assert!(own.mute.muted && own.mute.until.is_some());
    change(
        here,
        Change::Mute {
            muted: false,
            seconds: None,
        },
    )
    .await;
    change(
        None,
        Change::Mute {
            muted: true,
            seconds: None,
        },
    )
    .await;
    snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        server.marks.muted
            && server.marks.notifications.mute.until.is_none()
            && !server.text_channels().next().unwrap().marks.muted
            && server.marks.notifications.of(&general).level == Some(Level::Nothing)
    })
    .await;
    // As it was, for what follows.
    change(
        None,
        Change::Mute {
            muted: false,
            seconds: None,
        },
    )
    .await;
    change(None, Change::HideMutedChannels(false)).await;
    change(None, Change::Level(Some(Level::Mentions))).await;
    change(here, Change::Level(None)).await;
    snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        !server.marks.muted
            && server.marks.notifications.level == Some(Level::Mentions)
            && server.marks.notifications.of(&general).level.is_none()
    })
    .await;

    // A folder's menu changes its servers in one request to several
    // servers' settings: a mute with an end, a level and a switch, each
    // confirmed as the server's own.
    discord
        .change_servers_notifications(
            &[&guild],
            Change::Mute {
                muted: true,
                seconds: Some(900),
            },
        )
        .await
        .unwrap();
    discord
        .change_servers_notifications(&[&guild], Change::Level(Some(Level::Nothing)))
        .await
        .unwrap();
    discord
        .change_servers_notifications(&[&guild], Change::SuppressEveryone(true))
        .await
        .unwrap();
    let folded = snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        let settings = &server.marks.notifications;
        server.marks.muted
            && settings.mute.until.is_some()
            && settings.level == Some(Level::Nothing)
            && settings.suppress_everyone
    })
    .await;
    assert_eq!(
        ours(&folded).marks.notifications.of(&general).level,
        None,
        "its channels keep their own"
    );
    discord
        .change_servers_notifications(
            &[&guild],
            Change::Mute {
                muted: false,
                seconds: None,
            },
        )
        .await
        .unwrap();
    discord
        .change_servers_notifications(&[&guild], Change::SuppressEveryone(false))
        .await
        .unwrap();
    discord
        .change_servers_notifications(&[&guild], Change::Level(Some(Level::Mentions)))
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        !server.marks.muted
            && !server.marks.notifications.suppress_everyone
            && server.marks.notifications.level == Some(Level::Mentions)
    })
    .await;

    // Pinning #general to the top sets its override's flags, through the
    // settings of several servers at once, and keeps its level; unpinning
    // leaves the opt-in flag that pinning set.
    change(here, Change::Level(Some(Level::All))).await;
    let flags = ours(&discord.snapshots().borrow())
        .marks
        .notifications
        .of(&general)
        .pin_flags(true);
    assert_eq!(flags, 6144);
    discord
        .channel_flags(&guild, &general, flags)
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        let own = ours(snapshot).marks.notifications.of(&general);
        own.pinned() && own.level == Some(Level::All)
    })
    .await;
    discord.channel_flags(&guild, &general, 4096).await.unwrap();
    change(here, Change::Level(None)).await;
    let unpinned = snapshot_where(&discord, |snapshot| {
        let own = ours(snapshot).marks.notifications.of(&general);
        !own.pinned() && own.level.is_none()
    })
    .await;
    assert_eq!(ours(&unpinned).marks.notifications.of(&general).flags, 4096);

    // A Community server lists only the channels followed once Show All
    // Channels is off, which the server's own flags say, following channels
    // with it; a channel's flags take it off the list.
    post_control(server, "/_control/guild", r#"{"features": ["COMMUNITY"]}"#);
    snapshot_where(&discord, |snapshot| ours(snapshot).community).await;
    discord
        .show_all_channels(&guild, 16384, &[(general.clone(), 4096)])
        .await
        .unwrap();
    snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        server.follows_only() && server.marks.notifications.follows(&general, None)
    })
    .await;
    discord.channel_flags(&guild, &general, 0).await.unwrap();
    discord.show_all_channels(&guild, 0, &[]).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        let server = ours(snapshot);
        !server.follows_only() && !server.marks.notifications.follows(&general, None)
    })
    .await;
    post_control(server, "/_control/guild", r#"{"features": []}"#);
    snapshot_where(&discord, |snapshot| !ours(snapshot).community).await;

    // A category mutes as a channel does, and its channels show muted.
    let category = ours(&discord.snapshots().borrow())
        .text_channels
        .iter()
        .find(|channel| channel.id == general)
        .and_then(|channel| channel.parent.clone())
        .unwrap();
    let mute_category = |muted: bool| {
        let (discord, guild, category) = (discord.clone(), guild.clone(), category.clone());
        async move {
            let seconds = muted.then_some(900);
            discord
                .change_notifications(&guild, Some(&category), Change::Mute { muted, seconds })
                .await
                .unwrap();
        }
    };
    let general_muted = |snapshot: &Snapshot| {
        ours(snapshot)
            .text_channels()
            .any(|channel| channel.id == general && channel.marks.muted)
    };
    mute_category(true).await;
    snapshot_where(&discord, |snapshot| {
        general_muted(snapshot) && ours(snapshot).marks.notifications.of(&category).mute.muted
    })
    .await;
    mute_category(false).await;
    snapshot_where(&discord, |snapshot| !general_muted(snapshot)).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn follows_the_topic() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        bob,
        ..
    } = Fixture::start("follows_the_topic").await;
    let ours = |snapshot: &Snapshot| {
        snapshot
            .servers
            .iter()
            .find(|server| server.id == guild)
            .cloned()
            .unwrap()
    };
    // #general's topic comes with the server, and CHANNEL_UPDATE changes it.
    let topic = |snapshot: &Snapshot| {
        ours(snapshot)
            .text_channels
            .iter()
            .find(|channel| channel.id == general)
            .and_then(|channel| channel.topic.clone())
    };
    let first = topic(&discord.snapshots().borrow()).unwrap();
    assert!(first.contains(&format!("<@{bob}>")), "{first}");
    post_control(server, "/_control/topic", "New **plans**");
    snapshot_where(&discord, |snapshot| {
        topic(snapshot).as_deref() == Some("New **plans**")
    })
    .await;
    post_control(server, "/_control/topic", "");
    snapshot_where(&discord, |snapshot| topic(snapshot).is_none()).await;
    post_control(server, "/_control/topic", &first);
}
