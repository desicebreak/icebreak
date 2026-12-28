use super::*;

#[test]
fn the_latest_page_fits_what_was_kept() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    // Two full pages kept: 1000 to 1099.
    open.loaded(Load::Latest, shown(page(1050..1100)));
    open.loaded(Load::Earlier, shown(page(1000..1050)));
    assert!(!open.shown.complete);

    // Since then 1060 was deleted, 1099 edited, and 1100 to 1109 came.
    let mut latest = page((1060..1110).filter(|&id| id != 1060));
    latest.insert(0, message("1059", None));
    latest
        .iter_mut()
        .find(|message| message.id == "1099")
        .unwrap()
        .content = "edited".into();
    open.loaded(Load::Latest, shown(latest));
    assert_eq!(
        ids(&open),
        (1000..1110).filter(|&id| id != 1060).collect::<Vec<_>>()
    );
    assert_eq!(open.shown.messages[&1099].content, "edited");

    // A full page entirely newer than what's kept leaves a gap: only it stays.
    open.loaded(Load::Latest, shown(page(2000..2050)));
    assert_eq!(ids(&open), (2000..2050).collect::<Vec<_>>());
    assert!(!open.shown.complete);

    // A short page is the whole channel: what it lacks was deleted.
    open.loaded(Load::Latest, shown(page([2010, 2049])));
    assert_eq!(ids(&open), [2010, 2049]);
    assert!(open.shown.complete);
    open.loaded(Load::Latest, shown(vec![]));
    assert!(ids(&open).is_empty(), "every message deleted");
}

#[test]
fn messages_icebreak_does_not_show_still_fill_a_page() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    // Discord sent fifty, the oldest a boost that Icebreak doesn't show.
    let boosted = |messages| Page {
        messages,
        oldest: Some(1050),
        full: true,
        newest: false,
    };
    open.loaded(Load::Latest, boosted(page(1051..1100)));
    assert!(
        !open.shown.complete,
        "a full page with a boost isn't the start"
    );
    assert_eq!(
        open.earliest(),
        Some(1050),
        "earlier ones load from before the boost"
    );

    // A whole page of boosts moves on past them.
    open.loaded(
        Load::Earlier,
        Page {
            messages: vec![],
            oldest: Some(1000),
            full: true,
            newest: false,
        },
    );
    assert!(!open.shown.complete);
    assert_eq!(open.earliest(), Some(1000));
    open.loaded(Load::Earlier, shown(page(990..1000)));
    assert!(open.shown.complete);
    assert_eq!(open.earliest(), Some(990));

    // The latest page starting at a boost after what's kept leaves no gap.
    open.loaded(Load::Latest, boosted(page(1051..1100)));
    assert_eq!(open.earliest(), Some(990));
}

#[test]
fn closed_channels_keep_metadata_without_pinning_previews() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    let with_image = |id: u64| Message {
        attachments: vec![icebreak_discord_proto::message::Attachment {
            name: "a.png".into(),
            size: None,
            url: "".into(),
            image: true,
            dimensions: None,
            preview_url: Some(format!("preview/{id}")),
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
        ..message(&id.to_string(), None)
    };
    // Fifty more than it keeps, the newest page with pictures.
    let total = KEPT_MESSAGES as u64 + 50;
    open.loaded(
        Load::Latest,
        shown((total - 50..total).map(with_image).collect()),
    );
    for start in (0..(total - 50) / 50).rev().map(|page| page * 50) {
        open.loaded(Load::Earlier, shown(page(start..start + 50)));
    }
    for id in total - 50..total {
        let url = format!("preview/{id}");
        open.requested.insert(url.clone());
        open.picture(url, None);
    }
    open.shelve();
    assert_eq!(ids(&open), (50..total).collect::<Vec<_>>());
    assert!(!open.shown.complete, "the oldest went, so they load again");
    assert!(
        open.pictures.is_empty(),
        "closed channels do not own decoded pixels"
    );
    open.picture(format!("preview/{}", total - 30), None);
    assert!(
        open.pictures.is_empty(),
        "a preview it gave up arrives late"
    );
}

#[test]
fn changes_render_again_only_the_messages_they_change() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    let with_image = Message {
        attachments: vec![icebreak_discord_proto::message::Attachment {
            name: "a.png".into(),
            size: None,
            url: "".into(),
            image: true,
            dimensions: None,
            preview_url: Some("preview/9".into()),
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
        ..message("9", None)
    };
    open.loaded(
        Load::Latest,
        shown([page([3, 5, 7]), vec![with_image]].concat()),
    );
    let show = |open: &mut OpenChannel| {
        for order in [3, 5, 7, 9] {
            open.rendered.insert(order, Arc::default());
        }
    };
    let kept = |open: &OpenChannel| {
        let mut kept: Vec<u64> = open.rendered.keys().copied().collect();
        kept.sort();
        kept
    };
    show(&mut open);
    open.live(&Live::Reaction {
        channel: "11".into(),
        message: "5".into(),
        key: "👍".into(),
        emoji: "👍".into(),
        animated: false,
        me: false,
        added: true,
        user: String::new(),
    });
    assert_eq!(kept(&open), [3, 7, 9]);
    show(&mut open);
    open.edited(Message {
        content: "changed".into(),
        ..message("7", None)
    });
    open.live(&Live::Created(message("11", None)));
    assert_eq!(kept(&open), [3, 5, 9], "an edit, and a new message");
    show(&mut open);
    open.requested.insert("preview/9".into());
    open.picture("preview/9".into(), None);
    assert_eq!(kept(&open), [3, 5, 7], "its preview arrived");
    open.live(&Live::Names);
    assert_eq!(kept(&open), [3, 5, 7], "publishing checks for new names");
    open.shelve();
    assert_eq!(
        kept(&open),
        [3, 5, 7],
        "closed, it keeps text-only rendered rows"
    );
}

#[test]
fn animated_custom_emoji_reactions_keep_animated_url_without_appearing_in_text() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    let msg = Message {
        content: "plain text".into(),
        reactions: vec![icebreak_discord_proto::message::Reaction {
            key: ":party:".into(),
            emoji: "party:7".into(),
            animated: true,
            count: 1,
            me: false,
        }],
        ..message("5", None)
    };
    let emojis = super::render::custom_emoji(&msg);
    assert_eq!(emojis.len(), 1);
    assert!(emojis[0].animated);
    assert!(
        emojis[0].picture.contains("/emojis/7.webp"),
        "{}",
        emojis[0].picture
    );

    // Live reactions also preserve the animated flag.
    open.loaded(Load::Latest, shown(vec![message("6", None)]));
    assert!(open.live(&Live::Reaction {
        channel: "11".into(),
        message: "6".into(),
        key: ":dance:".into(),
        emoji: "dance:9".into(),
        animated: true,
        me: false,
        added: true,
        user: "2".into(),
    }));
    let live_emojis = super::render::custom_emoji(&open.shown.messages[&6]);
    assert_eq!(live_emojis.len(), 1);
    assert!(live_emojis[0].animated);
    assert!(
        live_emojis[0].picture.contains("/emojis/9.webp"),
        "{}",
        live_emojis[0].picture
    );
}

#[test]
fn votes_count_live_and_last_through_an_update_without_them() {
    use icebreak_discord_proto::message::{Poll, PollAnswer};
    let poll = |counted, votes: [usize; 2]| Poll {
        question: "Lunch?".into(),
        answers: votes
            .iter()
            .zip(1..)
            .map(|(votes, id)| PollAnswer {
                id,
                votes: *votes,
                ..Default::default()
            })
            .collect(),
        counted,
        ..Default::default()
    };
    let asked = |poll| Message {
        poll: Some(Box::new(poll)),
        ..message("5", None)
    };
    let votes = |open: &OpenChannel| -> Vec<(usize, bool)> {
        open.shown.messages[&5]
            .poll
            .as_ref()
            .unwrap()
            .answers
            .iter()
            .map(|answer| (answer.votes, answer.me))
            .collect()
    };
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(vec![asked(poll(true, [1, 0]))]));
    let vote = |answer, me, added| Live::Vote {
        channel: "11".into(),
        message: "5".into(),
        answer,
        me,
        added,
    };
    assert!(open.live(&vote(2, true, true)));
    assert!(open.live(&vote(1, false, false)));
    assert_eq!(votes(&open), [(0, false), (1, true)]);
    // An update without the votes keeps those counted; one with them
    // takes them, as when the poll closes, and keeps this account's own,
    // which an update everyone gets doesn't say.
    assert!(open.live(&Live::Updated(asked(poll(false, [0, 0])))));
    assert_eq!(votes(&open), [(0, false), (1, true)]);
    assert!(open.live(&Live::Updated(asked(poll(true, [4, 2])))));
    assert_eq!(votes(&open), [(4, false), (2, true)]);
}

#[test]
fn a_reply_keeps_its_original_through_an_update_that_leaves_it_out() {
    use icebreak_discord_proto::message::Reply;
    let reply = |reply, content: &str| Message {
        reply: Some(reply),
        content: content.into(),
        ..message("5", None)
    };
    let original = Reply::Message {
        id: "4".into(),
        author_id: "2".into(),
        author: "ann".into(),
        webhook: None,
        content: "lunch?".into(),
        has_image: true,
    };
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(vec![reply(original.clone(), "a gif")]));
    // The update that brings a link's preview doesn't say what became of the
    // original; it's still there.
    let unknown = Reply::Unknown { id: "4".into() };
    assert!(open.live(&Live::Updated(reply(unknown, "a gif, previewed"))));
    assert_eq!(open.shown.messages[&5].reply, Some(original));
    assert_eq!(open.shown.messages[&5].content, "a gif, previewed");
    // One that says it was deleted is believed.
    assert!(open.live(&Live::Updated(reply(Reply::Deleted, "a gif, previewed"))));
    assert_eq!(open.shown.messages[&5].reply, Some(Reply::Deleted));
}

#[test]
fn a_reply_on_screen_looks_its_original_up_once() {
    use icebreak_discord_proto::message::Reply;
    let unknown = |id: &str, original: &str| Message {
        reply: Some(Reply::Unknown {
            id: original.into(),
        }),
        ..message(id, None)
    };
    let shows = |open: &OpenChannel, order: u64| open.shown.messages[&order].reply.clone();
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(
        Load::Latest,
        shown(vec![
            message("4", None),
            unknown("5", "4"),
            unknown("6", "1"),
            unknown("7", "1"),
            unknown("8", "2"),
            unknown("9", ""),
        ]),
    );
    // Nothing is asked for until a reply shows.
    assert!(open.originals_wanted().is_empty());
    open.visible(["5", "6", "7"].map(|id| format!("d:{id}")).to_vec());
    // The one loaded is quoted without asking; two replies share one question.
    assert_eq!(open.originals_wanted(), ["1"]);
    assert!(matches!(shows(&open, 5), Some(Reply::Message { id, .. }) if id == "4"));
    assert!(open.originals_wanted().is_empty(), "asked once");
    // The answer quotes it in every reply to it, and no other.
    let original = Reply::Message {
        id: "1".into(),
        author_id: "2".into(),
        author: "ann".into(),
        webhook: None,
        content: "lunch?".into(),
        has_image: false,
    };
    open.original("1", Ok(Some(original.clone())));
    assert_eq!(shows(&open, 6), Some(original.clone()));
    assert_eq!(shows(&open, 7), Some(original));
    assert_eq!(shows(&open, 8), Some(Reply::Unknown { id: "2".into() }));
    // A reply to it that comes later isn't left waiting.
    assert!(open.live(&Live::Created(unknown("10", "1"))));
    open.visible(["10"].map(|id| format!("d:{id}")).to_vec());
    assert_eq!(open.originals_wanted(), ["1"]);
    open.original("1", Err("refused".into()));
    // One that's gone says so; a failure leaves the reply as it was, unasked again.
    open.visible(["8", "9"].map(|id| format!("d:{id}")).to_vec());
    assert_eq!(open.originals_wanted(), ["2"], "not one with no id");
    open.original("2", Err("refused".into()));
    assert_eq!(shows(&open, 8), Some(Reply::Unknown { id: "2".into() }));
    assert!(open.originals_wanted().is_empty());
    open.original("2", Ok(None));
    assert_eq!(shows(&open, 8), Some(Reply::Deleted));
}
