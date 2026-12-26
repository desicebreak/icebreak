use super::*;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn shows_embeds_and_media() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("shows_embeds_and_media").await;
    let control = reqwest::Client::new();
    let mut live = discord.live();
    // Link previews: the article's arrives in an update, as Discord crawls
    // the page after the message is sent. A GIF link shows as a picture,
    // without its address.
    control
        .post(format!("{server}/_control/embeds"))
        .send()
        .await
        .unwrap();
    let article = live_where(&mut live, |event| match event {
        Live::Updated(message) if !message.embeds.is_empty() => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(article.embeds[0].provider.as_deref(), Some("Example News"));
    assert_eq!(article.attachments[0].shown, Shown::Embed(0));
    let latest = discord
        .history(&guild, &general, Span::Latest)
        .await
        .unwrap()
        .messages;
    let [.., video, gif, card] = latest.as_slice() else {
        panic!("the embeds were posted");
    };
    assert!(video.embeds[0].video);
    assert_eq!(video.attachments[0].shown, Shown::Poster(0));
    assert!(gif.content.is_empty() && gif.embeds.is_empty());
    assert_eq!(gif.attachments[0].shown, Shown::Message);
    assert!(gif.attachments[0].from_embed);
    assert_eq!(card.author, "Status Bot");
    assert_eq!(card.embeds[0].fields.len(), 4);
    // Pictures come from Discord's proxy; the linked site is never asked.
    // The GIF is an MP4, with its first frame as a picture.
    let preview = gif.attachments[0].preview_url.as_deref().unwrap();
    assert_eq!(
        &discord.download(preview, 1 << 20).await.unwrap()[4..8],
        b"ftyp"
    );
    let still = gif.attachments[0].still_url.as_deref().unwrap();
    assert!(!discord.download(still, 1 << 20).await.unwrap().is_empty());
    assert!(
        discord
            .download("https://example.com/bike.png", 1 << 20)
            .await
            .is_err()
    );
    // Suppressing embeds on someone else's message requires Manage Messages
    // (Mods); once granted, it sets SUPPRESS_EMBEDS without marking the
    // message edited, removes the preview, and restores the hidden link text.
    assert!(
        discord
            .suppress_embeds(&general, &gif.id, gif.flags)
            .await
            .is_err()
    );
    let alice = discord.snapshots().borrow().user_id.clone().unwrap();
    let mods = "1400000000000000110";
    discord
        .member_role(&guild, &alice, mods, true)
        .await
        .unwrap();
    let suppressed = discord
        .suppress_embeds(&general, &gif.id, gif.flags)
        .await
        .unwrap();
    assert_ne!(
        suppressed.flags & icebreak_discord_proto::message::SUPPRESS_EMBEDS,
        0
    );
    assert!(suppressed.embeds.is_empty() && suppressed.attachments.is_empty());
    assert!(!suppressed.edited);
    assert!(!suppressed.content.is_empty());
    let updated = live_where(&mut live, |event| match event {
        Live::Updated(message) if message.id == gif.id => Some(message),
        _ => None,
    })
    .await;
    assert_ne!(
        updated.flags & icebreak_discord_proto::message::SUPPRESS_EMBEDS,
        0
    );
    assert!(updated.attachments.is_empty());
    discord
        .member_role(&guild, &alice, mods, false)
        .await
        .unwrap();

    // An attached video plays from its file, which downloads as it plays,
    // under a poster the media proxy makes.
    control
        .post(format!("{server}/_control/clip"))
        .send()
        .await
        .unwrap();
    let posted = live_where(&mut live, |event| match event {
        Live::Created(message) if message.content == "Watch this" => Some(message),
        _ => None,
    })
    .await;
    let clip = &posted.attachments[0];
    assert!(!clip.image && clip.dimensions == Some((480, 270)));
    let poster = clip.preview_url.as_deref().unwrap();
    assert!(!discord.download(poster, 1 << 20).await.unwrap().is_empty());
    // It downloads in parts, as a browser asks for a video's: the whole
    // file from its start, or its last bytes alone, where an MP4's index
    // may be.
    let video_url = clip.video_url.as_deref().unwrap();
    let (start, size, downloaded) = download_part(&discord, video_url, 0, None).await;
    assert_eq!((start, size), (0, clip.size));
    assert_eq!(Some(downloaded.len() as u64), clip.size);
    assert_eq!(&downloaded[4..8], b"ftyp");
    let end = downloaded.len() as u64;
    let (start, size, tail) = download_part(&discord, video_url, end - 100, None).await;
    assert_eq!((start, size), (end - 100, clip.size));
    assert_eq!(tail, downloaded[downloaded.len() - 100..]);
    let (start, _, middle) = download_part(&discord, video_url, 10, Some(20)).await;
    assert_eq!((start, middle.as_slice()), (10, &downloaded[10..20]));
    assert!(
        discord
            .download_part(video_url, 0, None, end - 1)
            .await
            .is_err(),
        "too large"
    );
    // A forward of it shows the clip it carries.
    let forward = live_where(&mut live, |event| match event {
        Live::Created(message) if message.forwarded => Some(message),
        _ => None,
    })
    .await;
    assert_eq!(forward.content, "Watch this");
    assert_eq!(forward.attachments, posted.attachments);
    // So does a linked post's, its card's thumbnail the poster.
    let linked = live_where(&mut live, |event| match event {
        Live::Created(message) if message.content.starts_with("https://vxtwitter.com/") => {
            Some(message)
        }
        _ => None,
    })
    .await;
    assert!(linked.embeds[0].video);
    let poster = &linked.attachments[0];
    assert_eq!(poster.shown, Shown::Poster(0));
    let (_, _, linked) =
        download_part(&discord, poster.video_url.as_deref().unwrap(), 0, None).await;
    assert_eq!(&linked[4..8], b"ftyp");
}

/// A CDN that fails or drops the connection is asked again, and a save goes
/// on from where it stopped: nobody hears of it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn downloads_carry_on_through_failures() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("downloads_carry_on_through_failures").await;
    // The picture is on the page before the newest.
    let latest = discord
        .history(&guild, &general, Span::Latest)
        .await
        .unwrap();
    let oldest = latest.oldest.unwrap().to_string();
    let messages = discord
        .history(&guild, &general, Span::Before(&oldest))
        .await
        .unwrap()
        .messages;
    let image = messages
        .iter()
        .flat_map(|message| &message.attachments)
        .find(|file| file.image && !file.from_embed)
        .expect("the fixture has a picture");
    let whole = discord.download_now(&image.url, 1 << 20).await.unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("saved.png");
    post_control(server, "/_control/cdn-faults?next=cut,503,cut", "");
    discord
        .save_attachment(&image.url, &path, 1 << 20)
        .await
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), whole);

    let view = image.view_url.as_deref().unwrap();
    post_control(server, "/_control/cdn-faults?next=503,cut,cut,503", "");
    let viewed = discord.download_wanted(view, 1 << 20).await.unwrap();
    assert!(viewed.starts_with(b"\x89PNG"));

    post_control(server, "/_control/cdn-faults?next=503,503", "");
    let (start, size, _) = download_part(&discord, &image.url, 8, None).await;
    assert_eq!((start, size), (8, Some(whole.len() as u64)));

    // One that isn't there is said to be gone at once.
    let missing = format!("{server}/attachments/1/2/missing.png");
    assert!(discord.download_wanted(&missing, 1 << 20).await.is_err());
}

/// A part of a file, as [`Discord::download_part`] gives it: where it
/// starts, the file's size, and its bytes.
pub(super) async fn download_part(
    discord: &Discord,
    url: &str,
    from: u64,
    to: Option<u64>,
) -> (u64, Option<u64>, Vec<u8>) {
    use futures_util::StreamExt;
    let mut part = discord.download_part(url, from, to, 1 << 20).await.unwrap();
    let mut data = Vec::new();
    while let Some(chunk) = part.chunks.next().await {
        data.extend_from_slice(&chunk.unwrap());
    }
    (part.start, part.size, data)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn highlights_mentions() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("highlights_mentions").await;
    // Bob calls on Alice every way Discord highlights for her, through her
    // Crew role among them, and two ways it doesn't.
    post_control(server, "/_control/mentions", "");
    let snapshot = discord.snapshots().borrow().clone();
    let me = snapshot.user_id.clone().unwrap();
    assert!(
        snapshot.servers[0]
            .marks
            .roles
            .contains(&"1400000000000000112".to_owned())
    );
    let latest = discord
        .history(&guild, &general, Span::Latest)
        .await
        .unwrap()
        .messages;
    let highlighted: Vec<bool> = latest[latest.len() - 7..]
        .iter()
        .map(|message| message.mentions_me(&me, Some(&snapshot.servers[0].marks)))
        .collect();
    assert_eq!(
        highlighted,
        [true, true, true, true, true, false, false],
        "by name, Crew, @everyone, @here and a reply; not Mods, nor nothing"
    );
}

/// Who reacted to a message, a page at a time, as a reaction's tooltip and
/// the Reactions window ask; and a moderator removing someone's reaction.
/// Part of [`talks_to_the_fake_server`], whose session it shares.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
pub(super) async fn lists_who_reacted_as_discords_client_does() {
    let fixture = Fixture::start("lists_who_reacted_as_discords_client_does").await;
    let discord = &fixture.discord;
    let server = fixture.server;
    let guild = fixture.guild.as_str();
    let general = fixture.general.as_str();
    let latest = discord.history(guild, general, Span::Latest).await.unwrap();
    let newest = latest
        .messages
        .iter()
        .find(|message| {
            message
                .reactions
                .iter()
                .any(|reaction| reaction.key == "🎉")
        })
        .expect("the fixture's newest message, with reactions");
    let id = newest.id.clone();
    let names = |people: &[icebreak_discord_api::service::Reactor]| -> Vec<(String, String, bool)> {
        people
            .iter()
            .map(|person| (person.name.clone(), person.username.clone(), person.me))
            .collect()
    };
    let first = discord
        .reactors(guild, general, &id, "🎉", None, 2)
        .await
        .unwrap();
    assert_eq!(
        names(&first),
        [
            ("Alice".into(), "alice".into(), true),
            ("Bob".into(), "bob".into(), false)
        ]
    );
    let rest = discord
        .reactors(guild, general, &id, "🎉", Some(&first[1].id), 100)
        .await
        .unwrap();
    assert_eq!(
        rest.iter()
            .map(|person| person.name.as_str())
            .collect::<Vec<_>>(),
        ["Carol", "Dave"]
    );
    assert!(!rest[0].avatar.is_empty());
    let pages = super::control(server, "GET", "/_control/reactor-pages", "");
    assert!(pages.contains("limit=2&type=0"), "{pages}");
    assert!(pages.contains(&format!("after={}", first[1].id)), "{pages}");

    // A moderator removes Dave's.
    discord
        .remove_reaction(general, &id, "🎉", &rest[1].id)
        .await
        .unwrap();
    let removed = super::control(server, "GET", "/_control/reactor-removals", "");
    assert!(removed.contains(&format!("🎉 {}", rest[1].id)), "{removed}");
}
