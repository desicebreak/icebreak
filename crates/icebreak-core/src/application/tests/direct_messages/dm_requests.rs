use super::*;
use icebreak_model::capability::Capability;
use icebreak_model::chat::{SearchHit, SearchSort, Searched};

#[test]
fn discord_friend_requests_are_sent_answered_and_cancelled() {
    use icebreak_discord_api::service::{FriendRequest, Snapshot, Status};
    let request = |id: &str, name: &str, incoming: bool| FriendRequest {
        user_id: id.into(),
        name: name.into(),
        avatar: format!("{id}.png"),
        incoming,
        spam: false,
    };
    let mut app = new_application();
    let effects = app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: vec!["2".into()].into(),
        friend_requests: vec![request("3", "Erin", true), request("4", "Dave", false)].into(),
        ..Default::default()
    }));
    assert!(
        !effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) if urls.iter().any(|url| url == "3.png")
        )),
        "off-screen list avatars wait for the UI"
    );
    assert!(matches!(
        app.dispatch(Action::LoadPictures(vec!["3.png".into()])).as_slice(),
        [Effect::Backend(Command::Media(MediaCommand::Pictures(urls)))] if urls == &["3.png"]
    ));
    let relations: Vec<_> = ["1", "2", "3", "4", "5"]
        .into_iter()
        .map(|user| app.state.relation(user))
        .collect();
    assert_eq!(
        relations,
        [
            Relation::Me,
            Relation::Friend,
            Relation::Incoming,
            Relation::Outgoing,
            Relation::Stranger
        ]
    );
    // Someone's menu offers what fits how they stand with this account.
    use MenuChoice::*;
    let choices: Vec<_> = ["1", "2", "3", "4", "5"]
        .into_iter()
        .map(|user| app.state.person_choices(user))
        .collect();
    assert_eq!(
        choices,
        [
            vec![CopyId],
            vec![Message, Call, Unfriend, Ignore, Block, CopyId],
            vec![AcceptFriend, Ignore, Block, CopyId],
            vec![CancelFriendRequest, Ignore, Block, CopyId],
            vec![AddFriend, Ignore, Block, CopyId],
        ]
    );
    let sent = |effects: Vec<Effect>| -> Option<(String, bool)> {
        match effects.as_slice() {
            [Effect::Backend(Command::People(PeopleCommand::Friend { user, add }))] => {
                Some((user.clone(), *add))
            }
            _ => None,
        }
    };
    assert_eq!(
        sent(app.dispatch(Action::Befriend("5".into()))),
        Some(("5".into(), true))
    );
    assert_eq!(
        sent(app.dispatch(Action::Befriend("3".into()))),
        Some(("3".into(), true))
    );
    assert_eq!(
        sent(app.dispatch(Action::Befriend("4".into()))),
        None,
        "already sent"
    );
    assert_eq!(
        sent(app.dispatch(Action::Befriend("2".into()))),
        None,
        "already friends"
    );
    assert_eq!(
        sent(app.dispatch(Action::RemoveFriendRequest("4".into()))),
        Some(("4".into(), false))
    );
    assert_eq!(
        sent(app.dispatch(Action::RemoveFriendRequest("2".into()))),
        None,
        "not unfriending"
    );
}

#[test]
fn leaving_a_group_dm_asks_first_and_may_tell_no_one() {
    use MenuChoice::*;
    let mut app = discord_dms(vec![]);
    let group = "discord:@me:31".to_owned();
    // After muting, as in Discord's menu; a one-to-one DM closes instead.
    assert_eq!(
        app.state.menu_choices(&group),
        [
            Pin,
            AddFavorite,
            Call,
            EditGroup,
            Mute,
            LeaveGroup,
            CopyLink,
            CopyId
        ]
    );
    assert!(
        !app.state
            .menu_choices("discord:@me:30")
            .contains(&LeaveGroup)
    );
    assert!(
        app.dispatch(Action::Place(PlaceAction::AskLeaveGroup(
            "discord:@me:30".into()
        )))
        .is_empty()
            && app.state.leave.is_none()
    );

    app.dispatch(Action::SelectRoom(group.clone()));
    assert!(
        app.dispatch(Action::Place(PlaceAction::AskLeaveGroup(group.clone())))
            .is_empty()
    );
    let dialog = app.state.leave.clone().unwrap();
    assert_eq!(
        (dialog.place.as_str(), dialog.name.as_str()),
        (group.as_str(), "Hikers")
    );
    assert!(
        dialog.group && !dialog.silent,
        "telling the others, unless ticked"
    );
    app.dispatch(Action::Place(PlaceAction::ToggleSilentLeave));
    assert!(app.state.leave.as_ref().unwrap().silent);
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::Leave)).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::LeaveGroup { room, silent: true }))]
            if *room == group
    ));
    app.dispatch(Action::Place(PlaceAction::ToggleSilentLeave));
    assert!(
        app.state.leave.as_ref().unwrap().silent,
        "not while it's leaving"
    );
    app.apply(Event::Server(ServerEvent::Left {
        place: group.clone(),
        result: Err("Couldn't leave the group: no".into()),
    }));
    let dialog = app.state.leave.clone().unwrap();
    assert!(!dialog.leaving && dialog.silent);
    assert_eq!(
        dialog.error.as_deref(),
        Some("Couldn't leave the group: no")
    );
    app.dispatch(Action::Place(PlaceAction::Leave));
    app.apply(Event::Server(ServerEvent::Left {
        place: group.clone(),
        result: Ok(()),
    }));
    assert!(app.state.leave.is_none());
    // Its CHANNEL_DELETE takes it out of the DM list, and off the screen.
    let mut snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    snapshot.conversations.retain(|known| known.id != "31");
    app.apply(discord_event(snapshot));
    assert!(app.state.rooms.iter().all(|room| room.id != group));
    assert_ne!(app.state.selected.as_deref(), Some(group.as_str()));

    // Discord takes it only while connected.
    let mut app = discord_dms(vec![]);
    app.state.discord_mut().online = false;
    assert!(!app.state.menu_choices(&group).contains(&LeaveGroup));
}

#[test]
fn peeking_at_a_dm_neither_opens_nor_reads_it() {
    use icebreak_discord_api::service::Conversation;
    let mut app = discord_dms(vec![Conversation {
        id: "32".into(),
        name: "Ben".into(),
        person: Some("3".into()),
        people: 2,
        unread: true,
        mentions: 2,
        ..Default::default()
    }]);
    let (open, peeked) = ("discord:@me:30".to_owned(), "discord:@me:32".to_owned());
    app.dispatch(Action::SelectRoom(open.clone()));
    app.dispatch(Action::Reading(true));
    let unread = |app: &Application| {
        let room = app
            .state
            .rooms
            .iter()
            .find(|room| room.id == peeked)
            .unwrap();
        (room.unread, room.mentions)
    };
    let before = unread(&app);
    assert_eq!(before.1, 2);
    // Only the messages are asked for: nothing opens, and nothing is read.
    assert!(matches!(
        app.dispatch(Action::Peek(Some(peeked.clone()))).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Peek { room }))] if *room == peeked
    ));
    assert_eq!(
        app.state.peek.as_ref().unwrap().messages,
        None,
        "on their way"
    );
    assert!(
        app.dispatch(Action::Peek(Some(peeked.clone()))).is_empty(),
        "asked for once"
    );
    let effects = app.apply(Event::Room(RoomEvent::Peeked {
        room: peeked.clone(),
        result: Ok(vec![message("d:8", false), message("d:9", false)]),
    }));
    assert!(
        !effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(
                Command::Room(RoomCommand::MarkRead { .. }) | Command::Room(RoomCommand::Open(_))
            )
        )),
        "nothing opens or reads"
    );
    let shown = app.state.peek.as_ref().unwrap().messages.clone();
    assert_eq!(shown.unwrap().unwrap()[1].item, "d:9");
    assert_eq!(app.state.selected.as_deref(), Some(open.as_str()));
    assert!(
        app.state
            .messages
            .iter()
            .all(|message| message.item != "d:9")
    );
    // Reading the open DM meanwhile reads only it.
    let effects = app.dispatch(Action::Reading(true));
    assert!(
        !effects.iter().any(|effect| matches!(
            effect,
            Effect::Backend(Command::Room(RoomCommand::MarkRead { room, .. })) if *room == peeked
        )),
        "the DM peeked at isn't read"
    );
    assert_eq!(unread(&app), before, "still unread, its mentions counted");

    // Closing it lets go of its messages; ones still on their way go too.
    app.dispatch(Action::Peek(None));
    assert!(app.state.peek.is_none());
    app.apply(Event::Room(RoomEvent::Peeked {
        room: peeked.clone(),
        result: Ok(vec![message("d:9", false)]),
    }));
    assert!(app.state.peek.is_none());
    // Only a Discord room is asked for, and not a forum.
    assert!(
        app.dispatch(Action::Peek(Some("!m:example.org".into())))
            .is_empty()
    );
    assert!(app.state.peek.is_none());
    let mut forum = ChatRoom::clone(&app.state.rooms[0]);
    forum.forum = true;
    let id = forum.id.clone();
    app.state.rooms.push(Arc::new(forum));
    assert!(app.dispatch(Action::Peek(Some(id))).is_empty());
    assert!(app.state.peek.is_none());
    assert_eq!(unread(&app), before);
}

#[test]
fn a_dms_pins_load_when_shown_and_close_with_the_conversation() {
    let mut app = discord_dms(vec![]);
    let dm = "discord:@me:30".to_owned();
    app.dispatch(Action::SelectRoom(dm.clone()));
    assert!(
        app.state
            .conversation_that(|can| can.contains(Capability::Pins))
            .is_some()
    );
    assert!(matches!(
        app.dispatch(Action::ShowPins(true)).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Pins { room }))] if *room == dm
    ));
    assert_eq!(
        app.state.pins.as_ref().unwrap().messages,
        None,
        "on their way"
    );
    app.apply(Event::Room(RoomEvent::Pins {
        room: "discord:@me:31".into(),
        result: Ok(vec![]),
    }));
    assert_eq!(
        app.state.pins.as_ref().unwrap().messages,
        None,
        "another DM's pins don't show"
    );
    app.apply(Event::Room(RoomEvent::Pins {
        room: dm,
        result: Ok(vec![message("d:9", false)]),
    }));
    let pinned = app.state.pins.as_ref().unwrap().messages.clone();
    assert_eq!(pinned.unwrap().unwrap()[0].item, "d:9");

    app.dispatch(Action::ShowPins(false));
    assert!(app.state.pins.is_none());
    app.dispatch(Action::ShowPins(true));
    app.dispatch(Action::SelectRoom("discord:@me:31".into()));
    assert!(app.state.pins.is_none(), "another conversation closes them");
}

#[test]
fn a_dm_search_loads_its_results_a_page_at_a_time() {
    let mut app = discord_dms(vec![]);
    let dm = "discord:@me:30".to_owned();
    app.dispatch(Action::SelectRoom(dm.clone()));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::Search("  trip ".into()))).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Search {
            place,
            query,
            sort: SearchSort::Newest,
            offset: 0,
        }))] if *place == dm && query == "trip"
    ));
    let page = |from: u32, count: u32| -> Vec<SearchHit> {
        (from..from + count)
            .map(|n| SearchHit {
                room: dm.clone(),
                message: message(&format!("d:{n}"), false),
                thread: None,
            })
            .collect()
    };
    let found_in =
        |sort, query: &str, offset: u32, result: Result<(u32, Vec<SearchHit>), String>| {
            Event::Room(RoomEvent::Found {
                place: dm.clone(),
                query: query.into(),
                sort,
                offset,
                result: result.map(|(total, hits)| Searched::Page {
                    total,
                    hits,
                    words: "trip".into(),
                    indexing_older: false,
                }),
            })
        };
    let found =
        |query: &str, offset: u32, result| found_in(SearchSort::Newest, query, offset, result);
    // While Discord indexes the DM, the search goes on, then shows that.
    let indexing = |again| {
        Event::Room(RoomEvent::Found {
            place: dm.clone(),
            query: "trip".into(),
            sort: SearchSort::Newest,
            offset: 0,
            result: Ok(Searched::Indexing { again }),
        })
    };
    app.apply(indexing(true));
    let search = app.state.search.as_ref().unwrap();
    assert!(search.indexing && search.loading);
    app.apply(found("old", 0, Ok((1, page(0, 1)))));
    assert!(
        app.state.search.as_ref().unwrap().results.is_empty(),
        "an earlier search's results don't show"
    );
    app.apply(found("trip", 0, Ok((30, page(0, 25)))));
    let search = app.state.search.as_ref().unwrap();
    assert!(!search.loading && !search.indexing);
    assert_eq!(
        (search.total, search.results.len(), search.pages()),
        (30, 25, 2)
    );
    assert_eq!(search.words, "trip");

    // Pages replace each other, one asked for at a time.
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SearchPage(1)))
            .as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Search {
            offset: 25,
            ..
        }))]
    ));
    assert!(
        app.dispatch(Action::Place(PlaceAction::SearchPage(0)))
            .is_empty(),
        "one page at a time"
    );
    app.apply(found("trip", 25, Err("Discord is busy.".into())));
    let search = app.state.search.as_ref().unwrap();
    assert_eq!(search.error.as_deref(), Some("Discord is busy."));
    app.dispatch(Action::Place(PlaceAction::SearchPage(1)));
    app.apply(found("trip", 25, Ok((30, page(25, 5)))));
    let search = app.state.search.as_ref().unwrap();
    assert_eq!((search.page, search.results.len()), (1, 5));
    assert!(search.error.is_none());
    assert!(
        app.dispatch(Action::Place(PlaceAction::SearchPage(2)))
            .is_empty(),
        "no third page"
    );

    // Another order starts again from the first page; the same order does
    // nothing.
    assert!(
        app.dispatch(Action::Place(PlaceAction::SearchSort(SearchSort::Newest)))
            .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SearchSort(SearchSort::Oldest)))
            .as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Search {
            sort: SearchSort::Oldest,
            offset: 0,
            ..
        }))]
    ));
    app.apply(found("trip", 0, Ok((30, page(0, 25)))));
    assert!(
        app.state.search.as_ref().unwrap().loading,
        "the newest page came late"
    );
    app.apply(found_in(
        SearchSort::Oldest,
        "trip",
        0,
        Ok((30, page(5, 25))),
    ));
    let search = app.state.search.as_ref().unwrap();
    assert_eq!(
        (search.page, search.results[0].message.item.as_str()),
        (0, "d:5")
    );
    // A search from the box is the newest first again, and keeps its
    // count meanwhile only in the same order.
    app.dispatch(Action::Place(PlaceAction::Search("trip".into())));
    let search = app.state.search.as_ref().unwrap();
    assert_eq!((search.sort, search.total), (SearchSort::Newest, 0));
    app.apply(found("trip", 0, Ok((30, page(0, 25)))));
    app.dispatch(Action::Place(PlaceAction::Search("trip".into())));
    assert_eq!(app.state.search.as_ref().unwrap().total, 30);
    app.dispatch(Action::Place(PlaceAction::ShowHiddenResults(true)));
    assert!(app.state.search.as_ref().unwrap().show_hidden);

    // A box holding only keys asks nothing, so nothing changes, as in
    // Discord's.
    assert!(
        app.dispatch(Action::Place(PlaceAction::Search("from: has:".into())))
            .is_empty()
    );
    assert_eq!(app.state.search.as_ref().unwrap().query, "trip");
    app.dispatch(Action::Place(PlaceAction::Search(" ".into())));
    assert!(app.state.search.is_none(), "an empty search ends it");

    // Discord stopped being asked while it indexes: the search shows that.
    app.dispatch(Action::Place(PlaceAction::Search("trip".into())));
    app.apply(indexing(false));
    let search = app.state.search.as_ref().unwrap();
    assert!(search.indexing && !search.loading && search.results.is_empty());
}
