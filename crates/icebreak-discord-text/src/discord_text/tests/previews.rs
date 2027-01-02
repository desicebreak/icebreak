use super::*;

#[test]
fn spoilers_go_to_discord_named_as_spoilers() {
    assert_eq!(upload_name("cat.png", true), "SPOILER_cat.png");
    assert_eq!(upload_name("SPOILER_cat.png", true), "SPOILER_cat.png");
    assert_eq!(upload_name("cat.png", false), "cat.png");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_file_marked_as_a_spoiler_arrives_as_one() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    command(
        Command::Room(RoomCommand::Open(room.clone())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| matches!(event, Event::Room(RoomEvent::Timeline { .. })).then_some(()),
    )
    .await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("scratch-file");
    std::fs::write(&path, "the butler did it").unwrap();
    command(
        Command::Room(RoomCommand::Send {
            room: room.clone(),
            body: String::new(),
            reply: None,
            options: Default::default(),
            files: vec![OutgoingFile {
                name: "plot.txt".into(),
                path,
                spoiler: true,
                description: Some("Who did it".into()),
            }],
        }),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    // Covered while it sends, and once Discord has it.
    let spoiler = |delivery: Delivery| {
        move |event: &Event| match event {
            Event::Room(RoomEvent::Timeline { messages, .. }) => messages
                .iter()
                .find(|message| {
                    message.delivery == delivery
                        && message
                            .attachments
                            .iter()
                            .any(|file| file.name.ends_with("plot.txt"))
                })
                .map(|message| message.attachments[0].clone()),
            _ => None,
        }
    };
    let sending = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        spoiler(Delivery::Uploading(0)),
    )
    .await;
    assert!(sending.spoiler);
    assert_eq!(sending.description.as_deref(), Some("Who did it"));
    let uploaded = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        spoiler(Delivery::Uploading(100)),
    )
    .await;
    assert!(uploaded.spoiler);
    let sent = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        spoiler(Delivery::Sent),
    )
    .await;
    assert!(sent.spoiler && sent.name == "SPOILER_plot.txt");
    assert_eq!(sent.description.as_deref(), Some("Who did it"));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_sent_picture_has_a_link_and_downloads_to_copy() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let mut channels = Channels::default();
    let room = discord::room_id(FAKE_GUILD, FAKE_GENERAL);
    command(
        Command::Room(RoomCommand::Open(room.clone())),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| matches!(event, Event::Room(RoomEvent::Timeline { .. })).then_some(()),
    )
    .await;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("copied.png");
    let picture = b"\x89PNG not really".to_vec();
    std::fs::write(&path, &picture).unwrap();
    command(
        Command::Room(RoomCommand::Send {
            room: room.clone(),
            body: String::new(),
            reply: None,
            options: Default::default(),
            files: vec![OutgoingFile::from(path)],
        }),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let (item, url) = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| match event {
            Event::Room(RoomEvent::Timeline { messages, .. }) => messages
                .iter()
                .find(|message| {
                    message.delivery == Delivery::Sent
                        && message
                            .attachments
                            .iter()
                            .any(|file| file.name == "copied.png")
                })
                .map(|message| (message.item.clone(), message.attachments[0].url.clone())),
            _ => None,
        },
    )
    .await;
    assert!(url.is_some_and(|url| url.ends_with("copied.png")));
    command(
        Command::Media(MediaCommand::CopyAttachment {
            room,
            item,
            index: 0,
        }),
        Ok(&discord),
        &mut channels,
        &done,
        &events,
    );
    let copied = until(
        &discord,
        &mut channels,
        &done,
        &mut finished,
        &mut received,
        |event| match event {
            Event::Media(MediaEvent::Copied(copied)) => Some(copied.clone()),
            _ => None,
        },
    )
    .await;
    assert_eq!(copied, Ok(picture));
}

#[test]
fn changing_the_view_drops_old_previews_and_ignores_late_downloads() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(
        Load::Latest,
        shown(vec![
            Message {
                attachments: vec![icebreak_discord_proto::message::Attachment {
                    name: "a.png".into(),
                    size: None,
                    url: "image".into(),
                    image: true,
                    dimensions: Some((1, 1)),
                    preview_url: Some("preview".into()),
                    view_url: None,
                    still_url: None,
                    video_url: None,
                    audio: false,
                    shown: Shown::Message,
                    from_embed: false,
                    link_url: None,
                    animated: false,
                    spoiler: false,
                    description: None,
                }],
                ..message("1", None)
            },
            message("2", None),
        ]),
    );
    open.rendered.insert(1, Arc::default());
    let viewport = ["d:2".to_owned()];
    assert!(open.nearby_media(&viewport, 0).is_empty());
    assert_eq!(open.nearby_media(&viewport, 1), ["preview"]);
    assert!(open.nearby_media(&viewport, 1).is_empty(), "already queued");
    assert!(open.requested.is_empty(), "no foreground decode");
    assert!(open.visible(vec!["d:1".into()]));
    assert!(!open.visible(vec!["d:1".into()]));
    open.requested.insert("preview".into());
    let picture = Arc::new(Picture {
        width: 1,
        height: 1,
        rgba: icebreak_model::chat::Pixels::new(1, 1, vec![0; 4]),
        ..Default::default()
    });
    let weak = Arc::downgrade(&picture);
    open.picture("preview".into(), Some(picture));
    assert!(open.pictures["preview"].is_some());
    open.rendered.insert(1, Arc::default());
    open.rendered.insert(2, Arc::default());
    assert!(open.visible(vec!["d:2".into()]));
    assert!(open.pictures.is_empty() && open.requested.is_empty());
    assert_eq!(
        open.rendered.keys().collect::<Vec<_>>(),
        [&2],
        "a row without a preview shows the same anywhere"
    );
    open.picture("preview".into(), Some(Arc::new(Picture::default())));
    assert!(
        open.pictures.is_empty(),
        "a late download cannot repopulate old rows"
    );
    let cached = open.previews.lock().unwrap().get("preview").unwrap();
    assert!(Arc::ptr_eq(&cached, &weak.upgrade().unwrap()));
    drop(cached);
    assert_eq!(
        weak.strong_count(),
        1,
        "only the shared cache owns the decoded pixels"
    );
    open.shelve();
    assert_eq!(weak.strong_count(), 1);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn previews_follow_the_view_and_share_cache_across_channels() {
    let discord = fake_discord().await;
    let (done, mut finished) = tokio::sync::mpsc::unbounded_channel();
    let previews = channels::SharedPreviews::default();
    let with_image = |id: &str| Message {
        attachments: vec![icebreak_discord_proto::message::Attachment {
            name: "a.png".into(),
            size: None,
            url: "".into(),
            image: true,
            dimensions: Some((720, 540)),
            preview_url: Some(format!(
                "{}/external/viewport-{id}/720x540.png",
                icebreak_discord_proto::client::test_server().unwrap()
            )),
            view_url: None,
            still_url: None,
            video_url: None,
            audio: false,
            shown: Shown::Message,
            from_embed: false,
            link_url: None,
            animated: false,
            spoiler: false,
            description: None,
        }],
        ..message(id, None)
    };
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.previews = previews.clone();
    open.loaded(Load::Latest, shown(vec![with_image("1"), with_image("2")]));
    assert!(
        open.publish(&discord, &done)
            .iter()
            .all(|row| row.attachments[0].preview.is_none())
    );
    assert!(
        open.requested.is_empty(),
        "loading history alone does not download images"
    );
    open.visible(vec!["d:1".into()]);
    open.publish(&discord, &done);
    assert_eq!(open.requested.len(), 1);
    let work = tokio::time::timeout(Duration::from_secs(10), finished.recv())
        .await
        .unwrap()
        .unwrap();
    let Done::Picture { url, picture, .. } = work else {
        panic!("expected the visible preview")
    };
    let source = picture.as_ref().unwrap().clone();
    open.picture(url, picture);
    let rows = open.publish(&discord, &done);
    assert!(Arc::ptr_eq(
        rows[0].attachments[0].preview.as_ref().unwrap(),
        &source
    ));
    assert!(rows[1].attachments[0].preview.is_none());
    drop(rows);
    open.shelve();
    assert!(open.pictures.is_empty());
    assert!(
        !open.rendered.contains_key(&1)
            && open
                .rendered
                .values()
                .all(|row| row.attachments.iter().all(|a| a.preview.is_none())),
        "closed channels drop rows holding decoded previews"
    );
    // A different chat using the same URL also reuses the cached allocation.
    let mut other = OpenChannel::new("discord:10:12").unwrap();
    other.previews = previews;
    other.loaded(Load::Latest, shown(vec![with_image("1")]));
    other.visible(vec!["d:1".into()]);
    let rows = other.publish(&discord, &done);
    assert!(Arc::ptr_eq(
        rows[0].attachments[0].preview.as_ref().unwrap(),
        &source
    ));
    assert!(
        other.requested.is_empty(),
        "cache hits do not start another download"
    );
    other.visible(vec![]);
    assert!(
        other.publish(&discord, &done)[0].attachments[0]
            .preview
            .is_none()
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
async fn a_members_mention_has_no_colour_of_its_own_but_a_roles_has() {
    let discord = fake_discord().await;
    // The channel's history tells whose roles Bob's are.
    discord
        .history(
            FAKE_GUILD,
            FAKE_GENERAL,
            icebreak_discord_api::api::Span::Latest,
        )
        .await
        .unwrap();
    let bob = "1400000000000000002";
    // The history's members reach the snapshot on the service's own task, a
    // moment after `history` returns.
    let mut snapshots = discord.snapshots();
    let snapshot = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        snapshots.wait_for(|snapshot| {
            snapshot
                .servers
                .iter()
                .find(|server| server.id == FAKE_GUILD)
                .is_some_and(|server| discord.color(server, bob).is_some())
        }),
    )
    .await
    .expect("Bob's roles arrive with the history")
    .expect("the service is running")
    .clone();
    let server = snapshot
        .servers
        .iter()
        .find(|server| server.id == FAKE_GUILD)
        .expect("the fake's server");
    let mods = "1400000000000000110";
    // Bob's name is in the Mods colour, which his mention doesn't take.
    assert_eq!(discord.color(server, bob), Some(0x3498db), "Bob is a Mod");
    let mentions = rendered(&discord, Some(server), &format!("<@{bob}> and <@&{mods}>")).mentions;
    let colour = |target: &Target| {
        mentions
            .iter()
            .find(|mention| &mention.target == target)
            .map(|mention| mention.color)
    };
    assert_eq!(colour(&Target::User(bob.into())), Some(None));
    assert_eq!(colour(&Target::Role(mods.into())), Some(Some(0x3498db)));
}
