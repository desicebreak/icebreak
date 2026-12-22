//! Reading, sending and changing messages, and what they hold.

use super::*;

mod reports_messages;
mod sends_edits_and_deletes;
mod shows_embeds_and_media;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn scrolls_one_member_list_sized_to_its_full_count() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::open(
        "scrolls_one_member_list_sized_to_its_full_count",
        false,
        1000,
    )
    .await;
    let mut live = discord.live();
    // The rows of #general's list as it comes when `check` holds.
    let list = |check: fn(&[usize]) -> bool| {
        let general = general.clone();
        move |event| match event {
            Live::Members {
                channel,
                members,
                rows: Some(rows),
            } if channel == general && check(&rows.members) => Some((members, rows)),
            _ => None,
        }
    };
    let requests = || self::control(server, "GET", "/_control/list-requests", "");

    // Opened, the list is sized to everyone in it, its first range sent.
    discord.view(&guild, Some(&general));
    let (members, rows) = live_where(&mut live, list(|_| true)).await;
    assert_eq!(
        rows.total,
        1004 + rows.headings.len(),
        "Alice's four and 1,000 more"
    );
    assert_eq!(rows.members.len(), members.len());
    assert!(rows.members.iter().all(|row| *row < 100));
    assert_eq!(requests(), "1");

    // Scrolled to rows 450 to 470: the range around them comes, and the
    // first stays; the rows between are placeholders.
    discord.member_rows(&guild, &general, 450, 470);
    let (members, rows) =
        live_where(&mut live, list(|rows| rows.iter().any(|row| *row >= 400))).await;
    assert!(
        rows.members
            .iter()
            .all(|row| *row < 100 || (400..500).contains(row))
    );
    assert_eq!(rows.members.iter().filter(|row| **row >= 400).count(), 100);
    let at = rows.members.iter().position(|row| *row == 450).unwrap();
    assert!(members[at].name.starts_with("Member "));
    assert_eq!(requests(), "2");

    // Back at the top, Discord stops sending them, and they go.
    discord.member_rows(&guild, &general, 0, 20);
    live_where(&mut live, list(|rows| rows.iter().all(|row| *row < 100))).await;
    assert_eq!(requests(), "3");

    // Rows in view that need no other range ask for nothing; the end of
    // the list does.
    discord.member_rows(&guild, &general, 0, 25);
    discord.member_rows(&guild, &general, 1000, 1006);
    let (_, rows) = live_where(&mut live, list(|rows| rows.iter().any(|row| *row >= 1000))).await;
    assert_eq!(rows.members.last(), Some(&(rows.total - 1)));
    assert_eq!(requests(), "4");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn reads_history_and_member_lists() {
    let Fixture {
        _fake,
        discord,
        server,
        snapshot,
        guild,
        general,
        lounge,
        bob,
    } = Fixture::start("reads_history_and_member_lists").await;
    // READY, then the voice states from READY_SUPPLEMENTAL, which the
    // fixture waited for.
    assert_eq!(snapshot.servers.len(), 1);
    let server_shown = &snapshot.servers[0];
    assert_eq!(server_shown.name, "Server");
    let general_shown = server_shown.text_channels().next().unwrap();
    assert_eq!(general_shown.name, "general");
    assert!(
        general_shown.marks.unread,
        "the fixture leaves the last messages unread"
    );
    assert_eq!(server_shown.voice_channels[0].name, "Lounge");
    let in_voice: Vec<_> = snapshot.voice[&lounge]
        .iter()
        .map(|member| member.name.as_str())
        .collect();
    assert_eq!(in_voice, ["Bob", "Carol", "Dave"]);
    assert!(snapshot.voice[&lounge][0].streaming, "Bob is live");
    assert_eq!(snapshot.voice[&lounge][0].user_id, bob);
    let last_read = general_shown.marks.last_read;

    // Two pages of history: 50, then the rest, oldest first. The latest
    // starts with a boost, which counts but doesn't show.
    let latest = discord
        .history(&guild, &general, Span::Latest)
        .await
        .unwrap();
    assert!(latest.full);
    let (oldest, latest) = (latest.oldest.unwrap(), latest.messages);
    assert_eq!(latest.len(), 49);
    assert!(oldest < latest[0].order());
    assert_eq!(
        last_read.to_string(),
        latest[latest.len() - 6].id,
        "read up to the fixture's last five messages"
    );
    let older = discord
        .history(&guild, &general, Span::Before(&oldest.to_string()))
        .await
        .unwrap();
    assert!(!older.full);
    let older = older.messages;
    assert_eq!(older.len(), 10);
    assert!(older[0].content.starts_with("Welcome to **Icebreak**"));
    assert_eq!(
        (older[0].reactions[0].count, older[0].reactions[0].me),
        (2, true)
    );
    assert!(older[3].reply.is_some());
    // A jump asks for the messages around one, and scrolling down from
    // there for those after, as Discord's client does.
    let welcome = &older[0].id;
    let around = discord
        .history(&guild, &general, Span::Around(welcome))
        .await
        .unwrap();
    assert_eq!(
        &around.messages[0].id, welcome,
        "nothing is before the first"
    );
    assert!(around.messages.len() >= 20 && around.messages.len() <= 26);
    assert!(!around.full, "so it reaches the channel's start");
    assert!(!around.newest, "half a page from it on, so more may follow");
    let last = &latest.last().unwrap().id;
    let around_last = discord
        .history(&guild, &general, Span::Around(last))
        .await
        .unwrap();
    assert!(around_last.newest, "the newest message is the last");
    assert!(around_last.full, "and half a page is before it");
    let newest = around.messages.last().unwrap().id.clone();
    let after = discord
        .history(&guild, &general, Span::After(&newest))
        .await
        .unwrap();
    assert!(!after.full, "the rest of the channel");
    assert!(after.messages[0].order() > around.messages.last().unwrap().order());
    assert_eq!(
        after.messages.last().map(|message| &message.id),
        latest.last().map(|message| &message.id),
        "up to the newest, oldest first"
    );
    let image = &older[1].attachments[0];
    let preview = discord
        .download(image.preview_url.as_deref().unwrap(), 1 << 20)
        .await
        .unwrap();
    assert!(preview.starts_with(b"\x89PNG"));
    assert_eq!(&preview[16..24], &[0, 0, 2, 38, 0, 0, 1, 88], "550x344");

    // The channel's member list arrives once it's on screen, grouped as in
    // Discord: the hoisted Mods role, then online, then offline.
    let mut live = discord.live();
    discord.view(&guild, Some(&general));
    let members = live_where(&mut live, |event| match event {
        Live::Members {
            channel, members, ..
        } if channel == general => Some(members),
        _ => None,
    })
    .await;
    let listed: Vec<_> = members
        .iter()
        .map(|member| (member.name.as_str(), member.group.as_str(), member.presence))
        .collect();
    assert_eq!(
        listed,
        [
            ("Bob", "Mods — 1", Presence::DoNotDisturb),
            ("Alice", "Online — 2", Presence::Online),
            ("Carol", "Online — 2", Presence::Idle),
            ("Dave", "Offline — 1", Presence::Offline)
        ]
    );
    assert_eq!(members[0].color, Some(0x3498db), "the Mods role's blue");
    assert_eq!(members[0].activity.as_deref(), Some("Playing Factorio"));
    assert_eq!(
        members[2].activity.as_deref(),
        Some("🌙 back later\nafter dinner, probably")
    );
    assert!(
        members[2].avatar.contains("/guilds/"),
        "Carol's server avatar"
    );

    // Lounge has the same readers as #general, so it shares the list
    // without asking Discord again, and so does going back.
    discord.view(&guild, Some(&lounge));
    let shared = live_where(&mut live, |event| match event {
        Live::Members {
            channel, members, ..
        } if channel == lounge => Some(members),
        _ => None,
    })
    .await;
    assert_eq!(shared, members);
    discord.view(&guild, Some(&general));
    live_where(&mut live, |event| match event {
        Live::Members { channel, .. } if channel == general => Some(()),
        _ => None,
    })
    .await;
    assert_eq!(
        self::control(server, "GET", "/_control/list-requests", ""),
        "1"
    );

    // Hidden from Bots, Lounge has a list of its own. Asking for it stops
    // #general's, whose rows show again at once, without asking again.
    post_control(server, "/_control/hide-from-bots", &lounge);
    snapshot_where(&discord, |snapshot| {
        snapshot.servers.iter().any(|server| {
            server
                .voice_channels
                .iter()
                .any(|channel| channel.id == lounge && !channel.overwrites.is_empty())
        })
    })
    .await;
    discord.view(&guild, Some(&lounge));
    let own = live_where(&mut live, |event| match event {
        Live::Members {
            channel, members, ..
        } if channel == lounge => Some(members),
        _ => None,
    })
    .await;
    assert_eq!(own, members);
    discord.view(&guild, Some(&general));
    let again = live_where(&mut live, |event| match event {
        Live::Members {
            channel, members, ..
        } if channel == general => Some(members),
        _ => None,
    })
    .await;
    assert_eq!(again, members, "#general's list as it was");
    assert_eq!(
        self::control(server, "GET", "/_control/list-requests", ""),
        "2"
    );

    // Invisible, Alice's row shows her offline, as Discord's apps show
    // their own account, though Discord still lists her online.
    let alice = |members: Vec<ListedMember>| {
        members
            .into_iter()
            .find(|member| member.name == "Alice")
            .map(|member| member.presence)
    };
    for (status, presence) in [
        ("invisible", Presence::Offline),
        ("online", Presence::Online),
    ] {
        discord.set_status(status).await.unwrap();
        let shown = live_where(&mut live, |event| match event {
            Live::Members {
                channel, members, ..
            } if channel == general => Some(members),
            _ => None,
        })
        .await;
        assert_eq!(alice(shown), Some(presence), "{status}");
    }
    post_control(server, "/_control/hide-from-bots", "");

    let account = snapshot.account.as_ref().expect("the account");
    assert_eq!(account.name, "Alice");
    assert!(
        account
            .avatar
            .contains("/avatars/1400000000000000001/alice1.png")
    );

    // Reading the channel clears its unread mark.
    discord.mark_read(&guild, &general, true);
    let newest = latest.last().unwrap().id.clone();
    snapshot_where(&discord, |snapshot| {
        let general = snapshot.servers[0].text_channels().next().unwrap().marks;
        !general.unread && general.last_read.to_string() == newest
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn a_reply_looks_up_the_original_discord_left_out() {
    let Fixture {
        _fake,
        discord,
        server,
        guild,
        general,
        ..
    } = Fixture::start("a_reply_looks_up_the_original_discord_left_out").await;
    let history = async || {
        discord
            .history(&guild, &general, Span::Latest)
            .await
            .unwrap()
            .messages
    };
    let first = history().await.swap_remove(0);
    let reply = control(
        server,
        "POST",
        &format!("/_control/unlooked-reply?channel={general}&to={}", first.id),
        "",
    );
    let replied = history()
        .await
        .into_iter()
        .find(|message| message.id == reply.trim())
        .unwrap();
    assert_eq!(
        replied.reply,
        Some(Reply::Unknown {
            id: first.id.clone()
        })
    );
    let original = discord.original(&guild, &general, &first.id).await.unwrap();
    assert!(
        matches!(&original, Some(Reply::Message { id, content, .. })
            if *id == first.id && *content == first.content),
        "{original:?}"
    );
    // Asking around one that's gone answers with its neighbor.
    let gone = (first.id.parse::<u64>().unwrap() - 1).to_string();
    assert_eq!(
        discord.original(&guild, &general, &gone).await.unwrap(),
        None
    );
}
