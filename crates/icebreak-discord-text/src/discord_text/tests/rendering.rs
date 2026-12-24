use super::*;

#[test]
fn messages_render_again_once_what_they_show_changes() {
    use icebreak_discord_proto::marked::{ChannelMarks, MarkedServer, ServerMarks};
    let server = |name: &str, unread: bool| {
        let server = icebreak_discord_proto::ready::Server {
            id: "10".into(),
            text_channels: vec![icebreak_discord_proto::ready::Channel {
                id: "11".into(),
                name: name.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        Some(MarkedServer::marked(server, ServerMarks::default(), |_| {
            ChannelMarks {
                unread,
                ..Default::default()
            }
        }))
    };
    let rendering = |names: u64, server| Rendering {
        names,
        me: "1".into(),
        blocked: vec![].into(),
        ignored: Default::default(),
        server,
        may_pin: false,
        may_forward: false,
        deletes: Deletes::Own,
        moderates: false,
    };
    let shown = rendering(1, server("general", false));
    assert!(
        shown.alike(&rendering(1, server("general", true))),
        "unread"
    );
    assert!(
        !shown.alike(&rendering(1, server("chat", false))),
        "renamed"
    );
    // This account's roles decide which mentions call on it.
    let mut roles = shown.server.clone().unwrap();
    Arc::make_mut(&mut roles.marks).roles = vec!["20".into()];
    assert!(!shown.alike(&rendering(1, Some(roles))), "roles");
    assert!(
        !shown.alike(&rendering(2, server("general", false))),
        "names"
    );
    assert!(!shown.alike(&Rendering {
        blocked: vec!["2".into()].into(),
        ..rendering(1, server("general", false))
    }));
    assert!(
        !shown.alike(&Rendering {
            may_pin: true,
            ..rendering(1, server("general", false))
        }),
        "may pin"
    );
    assert!(
        !shown.alike(&Rendering {
            may_forward: true,
            ..rendering(1, server("general", false))
        }),
        "may forward"
    );
    assert!(
        !shown.alike(&Rendering {
            deletes: Deletes::Any,
            ..rendering(1, server("general", false))
        }),
        "may delete others' messages"
    );
    assert!(
        !shown.alike(&Rendering {
            moderates: true,
            ..rendering(1, server("general", false))
        }),
        "may time members out"
    );
    // Reordered roles change whom this account outranks.
    let mut reordered = shown.server.clone().unwrap();
    let mut positions = (*reordered.server).clone();
    positions.role_positions = Arc::new([("20".to_owned(), 3)].into_iter().collect());
    reordered.server = Arc::new(positions);
    assert!(
        !shown.alike(&rendering(1, Some(reordered))),
        "role positions"
    );
    // So does handing the server to someone else.
    let mut handed = shown.server.clone().unwrap();
    let mut owner = (*handed.server).clone();
    owner.owner_id = Some("77".into());
    handed.server = Arc::new(owner);
    assert!(!shown.alike(&rendering(1, Some(handed))), "the owner");
}

#[test]
fn a_moderator_sees_the_timeouts_of_those_it_outranks() {
    // 1 moderates with the Mods role, above Helpers; 99 owns the server.
    let server = icebreak_discord_proto::ready::Server {
        id: "10".into(),
        owner_id: Some("99".into()),
        role_positions: Arc::new(
            [("20".to_owned(), 2), ("30".to_owned(), 1)]
                .into_iter()
                .collect(),
        ),
        ..Default::default()
    };
    let (mods, helpers) = (vec!["20".to_owned()], vec!["30".to_owned()]);
    let (mods, none): (&[String], &[String]) = (&mods, &[]);
    let until = 1_900_000_000_000;
    let me = ("1", mods);
    let shown = |author: &str, roles: &[String]| shown_timeout(&server, me, (author, roles), until);
    assert_eq!(shown("2", &helpers), Some(until), "a helper");
    assert_eq!(shown("2", none), Some(until), "a member without roles");
    assert_eq!(shown("3", mods), None, "an equal");
    assert_eq!(shown("99", none), None, "the owner");
    assert_eq!(shown("1", mods), None, "itself");
    // The owner outranks everyone else.
    assert_eq!(
        shown_timeout(&server, ("99", none), ("1", mods), until),
        Some(until)
    );
}

#[test]
fn missed_events_drop_a_closed_timeline_but_not_its_sends() {
    let mut channels = Channels::default();
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(page(1..=3)));
    open.pending.push(Pending {
        nonce: "100".into(),
        body: "hi".into(),
        reply: None,
        options: Default::default(),
        files: vec![],
        failed: true,
        upload_percent: 0,
    });
    channels.open = Some(open);
    channels.close();
    channels.missed();
    let reopened = channels.reopen("discord:10:11").unwrap();
    assert!(
        reopened.loaded && !reopened.synced && ids(&reopened) == [1, 2, 3],
        "kept messages stay visible while refreshing"
    );
    assert_eq!(
        reopened.pending.len(),
        1,
        "a send that failed stays to retry"
    );
}

#[test]
fn an_ephemeral_answer_goes_when_dismissed() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(page(1..=3)));
    let ephemeral = |id: &str, loading: bool| Message {
        ephemeral: true,
        loading,
        content: if loading {
            String::new()
        } else {
            "Noted".into()
        },
        ..message(id, None)
    };
    // The app thinks, then answers, only to this account.
    assert!(open.live(&Live::Created(ephemeral("4", true))));
    assert!(open.live(&Live::Updated(ephemeral("4", false))));
    // Discord's history never lists it; it stays till dismissed.
    open.loaded(Load::Latest, shown(page([1, 2, 3, 5])));
    assert!(open.message(4).is_some_and(|kept| kept.content == "Noted"));
    assert!(!open.dismiss("d:3"), "only an ephemeral one is dismissed");
    assert!(open.dismiss("d:4"));
    assert!(open.message(4).is_none());
    // An update the app sends after doesn't bring it back.
    assert!(!open.live(&Live::Updated(ephemeral("4", false))));
    assert!(open.message(4).is_none());
}

#[test]
fn a_page_asked_for_before_a_delete_doesnt_bring_the_message_back() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(page(1..=3)));
    // Someone deletes one, and this account another, while a page asked
    // for before is on its way.
    open.live(&Live::Deleted {
        channel: "11".into(),
        id: "2".into(),
    });
    open.deleted("3");
    open.loaded(Load::Latest, shown(page(1..=4)));
    assert!(open.shown.messages.keys().eq(&[1, 4]));
}

#[test]
fn a_pin_marks_its_message() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(page(1..=3)));
    open.pinned("2", true);
    assert!(open.message(2).unwrap().pinned);
    open.pinned("2", false);
    assert!(!open.message(2).unwrap().pinned);
}

#[test]
fn closed_channels_follow_live_events_and_open_again() {
    let mut channels = Channels::default();
    let mut first = OpenChannel::new("discord:10:11").unwrap();
    first.loaded(Load::Latest, shown(page([3, 5])));
    channels.open = Some(first);
    channels.close();
    assert!(channels.open.is_none());
    channels.follow(&Live::Created(message("7", None)));
    assert!(channels.get_mut("discord:10:11").is_some());
    let again = channels.reopen("discord:10:11").unwrap();
    assert_eq!(ids(&again), [3, 5, 7]);
    assert!(again.loaded);
    assert!(channels.reopen("discord:10:11").is_none(), "taken out");
    for channel in 0..=KEPT_CHANNELS as u64 {
        channels.open = OpenChannel::new(&format!("discord:10:{channel}"));
        channels.close();
    }
    assert_eq!(channels.recent.len(), KEPT_CHANNELS);
    assert!(
        channels.get_mut("discord:10:0").is_none(),
        "the oldest went"
    );
}

#[test]
fn a_busy_closed_channel_keeps_only_its_newest_messages() {
    let mut channels = Channels::default();
    let mut busy = OpenChannel::new("discord:10:11").unwrap();
    busy.loaded(Load::Latest, shown(page([1, 2])));
    channels.open = Some(busy);
    channels.close();
    let total = KEPT_MESSAGES as u64 + 50;
    for id in 3..=total {
        channels.follow(&Live::Created(message(&id.to_string(), None)));
    }
    let busy = channels.reopen("discord:10:11").unwrap();
    assert_eq!(ids(&busy), (51..=total).collect::<Vec<_>>());
    assert!(!busy.shown.complete, "the oldest went, so they load again");
}

#[test]
fn a_busy_open_channel_lets_go_of_messages_well_above_the_view() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(page([1, 2])));
    let view = |open: &mut OpenChannel, from: u64, to: u64| {
        open.visible((from..=to).map(|id| format!("d:{id}")).collect());
    };
    // The timeline follows its newest message, and says so as each comes.
    let come = |open: &mut OpenChannel, ids: std::ops::RangeInclusive<u64>| {
        for id in ids {
            open.live(&Live::Created(message(&id.to_string(), None)));
            open.let_go_above_view();
        }
    };
    // Without a view, nothing is known to be off screen.
    come(&mut open, 3..=400);
    assert_eq!(open.shown.messages.len(), 400);
    // Following the newest, it keeps the newest it keeps when closed.
    view(&mut open, 390, 400);
    come(&mut open, 401..=401);
    assert_eq!(ids(&open), (202..=401).collect::<Vec<_>>());
    assert!(!open.shown.complete, "the oldest went, so they load again");
    come(&mut open, 402..=500);
    assert_eq!(open.shown.messages.len(), 299, "not each time one comes");
    // Those in view and some above them stay, wherever the view is.
    view(&mut open, 220, 230);
    come(&mut open, 501..=600);
    assert_eq!(ids(&open).first(), Some(&202));
    view(&mut open, 400, 410);
    come(&mut open, 601..=601);
    assert_eq!(ids(&open).first(), Some(&350));
}

#[test]
fn a_window_of_older_messages_shows_in_place_of_the_newest_until_it_reaches_them() {
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    let newest = |open: &OpenChannel| -> Vec<u64> {
        open.latest
            .as_ref()
            .map(|latest| latest.messages.keys().copied().collect())
            .unwrap_or_default()
    };
    assert!(!open.synced);
    open.loaded(Load::Latest, shown(page(1000..1050)));
    assert!(open.synced, "the latest page came");
    // Around a message among the newest shown, they're what shows around
    // it, without asking.
    assert!(open.reaches(1020) && open.reaches(1000));
    assert!(!open.reaches(999));
    open.loaded(Load::Around(900), shown(page(875..925)));
    assert!(!open.reaches(900), "not while a window shows");
    assert!(open.detached());
    assert!(!open.shown.complete, "a whole half before the snowflake");
    assert_eq!(ids(&open), (875..925).collect::<Vec<_>>());
    assert_eq!(newest(&open), (1000..1050).collect::<Vec<_>>(), "kept");

    // New messages join the newest kept, not the window; edits show in both.
    assert!(!open.live(&Live::Created(message("1050", None))));
    assert_eq!(newest(&open).last(), Some(&1050));
    assert_eq!(ids(&open).last(), Some(&924));
    assert!(open.live(&Live::Updated(Message {
        content: "edited".into(),
        ..message("900", None)
    })));
    assert_eq!(open.shown.messages[&900].content, "edited");
    assert_eq!(open.newest(1).unwrap()[0].id, "1050");

    // Earlier pages grow it up to what a closed channel keeps, letting go
    // of its newest messages, which load again.
    for start in [825, 775, 725, 675] {
        open.loaded(Load::Earlier, shown(page(start..start + 50)));
    }
    assert_eq!(ids(&open), (675..875).collect::<Vec<_>>());
    // Newer pages keep the oldest, above what's on screen.
    open.loaded(Load::Later, shown(page(875..925)));
    open.loaded(Load::Later, shown(page(925..975)));
    assert_eq!(ids(&open), (675..975).collect::<Vec<_>>());
    assert!(open.detached());
    // One that reaches the newest kept shows them with it, as they are.
    open.loaded(Load::Later, shown(page(975..1025)));
    assert!(!open.detached());
    assert_eq!(ids(&open).last(), Some(&1050));
    assert_eq!(open.shown.messages[&1050].content, "1050");
    assert!(open.live(&Live::Created(message("1051", None))));

    // Back to the present, the newest show again as they were kept.
    open.loaded(Load::Around(500), shown(page(475..525)));
    let generation = open.generation;
    open.present();
    assert!(!open.detached());
    assert_eq!(ids(&open).first(), Some(&675), "the window went");
    assert_ne!(
        open.generation, generation,
        "pages for the window are dropped"
    );

    // A short page after a window is the newest, even with nothing kept.
    let mut fresh = OpenChannel::new("discord:10:11").unwrap();
    fresh.loaded(Load::Around(10), shown(page(5..15)));
    assert!(fresh.detached());
    assert!(
        fresh.shown.complete,
        "too few before the snowflake: the start"
    );
    fresh.loaded(Load::Later, shown(page(15..20)));
    assert!(!fresh.detached());
    assert_eq!(ids(&fresh), (5..20).collect::<Vec<_>>());

    // Less than half a page from the snowflake on reaches the newest
    // message, so it isn't a window, and the newest kept join it.
    let mut opened = OpenChannel::new("discord:10:11").unwrap();
    opened.loaded(Load::Latest, shown(page(100..150)));
    opened.loaded(
        Load::Around(130),
        Page {
            newest: true,
            ..shown(page(105..140))
        },
    );
    assert!(!opened.detached());
    assert_eq!(ids(&opened), (100..150).collect::<Vec<_>>());

    // Closing lets the window go.
    fresh.loaded(Load::Latest, shown(page(100..150)));
    fresh.loaded(Load::Around(7), shown(page(5..55)));
    assert!(fresh.detached());
    fresh.shelve();
    assert!(!fresh.detached());
    assert_eq!(ids(&fresh), (100..150).collect::<Vec<_>>());
}

#[test]
fn pages_for_what_showed_before_are_dropped() {
    let mut channels = Channels::default();
    let mut open = OpenChannel::new("discord:10:11").unwrap();
    open.loaded(Load::Latest, shown(page(100..150)));
    open.loading_earlier = true;
    open.present();
    open.generation += 1;
    channels.open = Some(open);
    let (done, _) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    finished(
        Done::History {
            room: "discord:10:11".into(),
            load: Load::Earlier,
            generation: 0,
            result: Ok(shown(page(50..100))),
        },
        None,
        &mut channels,
        &done,
        &events,
    );
    assert!(received.try_recv().is_err(), "nothing is said of it");
    assert_eq!(
        ids(channels.open.as_ref().unwrap()),
        (100..150).collect::<Vec<_>>()
    );
}

#[test]
fn prefetch_ignores_old_replies_and_never_publishes_to_another_room() {
    let room = "discord:@me:11";
    let mut channels = Channels::default();
    let mut open = OpenChannel::new(room).unwrap();
    open.latest_request = Some(2);
    channels.recent.push(open);
    let (done, _) = tokio::sync::mpsc::unbounded_channel();
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    for generation in [1, 2] {
        finished(
            Done::History {
                room: room.into(),
                load: Load::Latest,
                generation,
                result: Ok(shown(page([generation]))),
            },
            None,
            &mut channels,
            &done,
            &events,
        );
        assert!(received.try_recv().is_err());
        assert_eq!(channels.recent[0].synced, generation == 2);
    }
    assert_eq!(ids(&channels.reopen(room).unwrap()), [2]);
}
