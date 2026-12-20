use super::*;
use icebreak_app_conversation::default_thread_name;

#[test]
#[cfg(feature = "discord")]
fn forum_post_edits_validate_permissions_and_only_change_the_selected_field() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready;
    use icebreak_model::chat::ThreadEdit;
    const POST: &str = "discord:10:45";
    let mut app = connected();
    let snapshot = |user: &str, archived: bool| {
        discord_event(Snapshot {
            status: Status::Online,
            user_id: Some(user.into()),
            servers: vec![MarkedServer::from(ready::server(&serde_json::json!({
            "id": "10", "owner_id": "99", "properties": {"name": "Test"},
            "roles": [{"id": "10", "name": "@everyone", "position": 0, "permissions":
                (ready::permission::VIEW_CHANNEL | ready::permission::SEND_MESSAGES).to_string()}],
            "channels": [{"id": "15", "type": 15, "name": "ideas", "flags": 16,
                "available_tags": [
                    {"id": "7", "name": "Bug"}, {"id": "8", "name": "Idea"},
                    {"id": "9", "name": "Done", "moderated": true}
                ]}],
            "threads": [{"id": "45", "type": 11, "name": "Old title", "parent_id": "15",
                "guild_id": "10", "owner_id": "1", "applied_tags": ["7", "9"],
                "member": {"flags": 1, "join_timestamp": "2026-12-13T00:00:00Z"},
                "thread_metadata": {"archived": archived, "locked": false}}]
        })).unwrap())],
            ..Default::default()
        })
    };
    let ask = |ask| Action::Place(PlaceAction::AskChannel(ask));
    app.apply(snapshot("1", false));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:15".into()));
    app.dispatch(Action::Picker(PickerAction::SearchPosts("Old".into())));
    app.apply(Event::Room(RoomEvent::Threads {
        room: "discord:10:15".into(),
        query: Some("Old".into()),
        tags: vec![],
        offset: 0,
        result: Ok((
            vec![icebreak_model::chat::ListedThread {
                room: POST.into(),
                ..Default::default()
            }],
            false,
        )),
        starters: vec![],
    }));
    app.dispatch(ask(ChannelAsk::EditThread(POST.into())));
    assert_eq!(app.state.channel_dialog.as_ref().unwrap().name, "Old title");
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveChannel {
            kind: icebreak_model::chat::ChannelKind::Text,
            settings: icebreak_model::chat::ChannelSettings { name: "  Keep My Case  ".into(), ..Default::default() },
        })).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::EditThread {
            room, edit: ThreadEdit::Name(name),
        }))] if room == POST && name == "Keep My Case"
    ));
    let effects = app.apply(Event::Server(ServerEvent::ChannelSaved(Ok(None))));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::Threads {
            query: Some(query), ..
        })) if query == "Old"
    )));
    app.dispatch(ask(ChannelAsk::EditThreadTags(POST.into())));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveThreadTags(vec!["8".into(), "8".into()]))).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::EditThread {
            room, edit: ThreadEdit::Tags(tags),
        }))] if room == POST && tags == &["8", "9"]
    ));
    app.apply(Event::Server(ServerEvent::ChannelSaved(Ok(None))));
    assert!(app.menu_choices(POST).contains(&MenuChoice::CloseThread));
    assert!(!app.menu_choices(POST).contains(&MenuChoice::DeleteChannel));
    app.apply(snapshot("2", false));
    assert!(!app.menu_choices(POST).contains(&MenuChoice::EditThreadTags));
    app.apply(snapshot("2", true));
    let choices = app.menu_choices(POST);
    assert!(!choices.contains(&MenuChoice::LeaveThread));
    assert!(!choices.contains(&MenuChoice::ReopenThread));
    assert!(choices.contains(&MenuChoice::ChannelNotifications));
    assert_eq!(app.thread_followed(POST), None);
    app.apply(snapshot("99", true));
    let choices = app.menu_choices(POST);
    assert!(choices.contains(&MenuChoice::ReopenThread));
    assert!(choices.contains(&MenuChoice::DeleteChannel));
    assert!(!choices.contains(&MenuChoice::EditThread));

    let forum = app.state.forum.as_mut().unwrap();
    forum
        .list
        .archived
        .push(icebreak_model::chat::ListedThread {
            room: POST.into(),
            archived: true,
            ..Default::default()
        });
    forum.starters.insert(POST.into(), None);
    app.dispatch(ask(ChannelAsk::Delete(POST.into())));
    app.dispatch(Action::Place(PlaceAction::SaveChannel {
        kind: icebreak_model::chat::ChannelKind::Text,
        settings: icebreak_model::chat::ChannelSettings::default(),
    }));
    app.apply(Event::Server(ServerEvent::ChannelSaved(Ok(None))));
    let forum = app.state.forum.as_ref().unwrap();
    assert!(forum.list.archived.is_empty());
    assert!(!forum.starters.contains_key(POST));
}

#[test]
#[cfg(feature = "discord")]
fn reopening_a_public_thread_checks_send_permissions_and_lock_instead_of_membership() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{
        self,
        permission::{SEND_MESSAGES, SEND_MESSAGES_IN_THREADS, VIEW_CHANNEL},
    };
    let mut app = connected();
    let snapshot = |locked: bool, send: u64| {
        let mut server = ready::server(&serde_json::json!({
            "id": "10", "properties": {"name": "Test"},
            "roles": [{"id": "10", "name": "@everyone", "position": 0,
                       "permissions": (VIEW_CHANNEL | send).to_string()}],
            "channels": [{"id": "15", "type": 0, "name": "chat"}],
        }))
        .unwrap();
        // An archived thread opened separately, outside READY's joined threads.
        server.put_thread(&serde_json::json!({
            "id": "45", "type": 11, "name": "Plans", "parent_id": "15",
            "guild_id": "10", "thread_metadata": {"archived": true, "locked": locked}
        }));
        discord_event(Snapshot {
            status: Status::Online,
            user_id: Some("12".into()),
            servers: vec![MarkedServer::from(server)],
            ..Default::default()
        })
    };
    let send = SEND_MESSAGES | SEND_MESSAGES_IN_THREADS;
    app.apply(snapshot(false, send));
    assert_eq!(app.thread_state("discord:10:45"), Some((false, true)));
    let choices = app.menu_choices("discord:10:45");
    assert!(choices.contains(&MenuChoice::ReopenThread));
    assert!(!choices.contains(&MenuChoice::JoinThread));
    app.apply(snapshot(true, send));
    assert!(
        !app.menu_choices("discord:10:45")
            .contains(&MenuChoice::ReopenThread)
    );
    app.apply(snapshot(false, SEND_MESSAGES_IN_THREADS));
    assert!(
        !app.menu_choices("discord:10:45")
            .contains(&MenuChoice::ReopenThread)
    );
}

#[test]
fn a_threads_default_name_is_discords() {
    let named = |body: &str| {
        default_thread_name(&ChatMessage {
            body: body.into(),
            ..Default::default()
        })
    };
    assert_eq!(named("- # Short\nmore"), "Short");
    assert_eq!(named(""), "Thread");
    assert_eq!(named(&"x".repeat(50)), format!("{}...", "x".repeat(40)));
}

#[test]
#[cfg(feature = "discord")]
fn a_forum_shows_its_posts_as_discords_client_does() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{self, permission};
    use icebreak_model::chat::{ListedThread, PostStarter};
    let bits = |bits: u64| bits.to_string();
    let post = |id: &str, name: &str, last: &str, flags: u64, tags: &[&str]| {
        serde_json::json!({
            "id": id, "type": 11, "name": name, "parent_id": "15", "guild_id": "10",
            "last_message_id": last, "flags": flags, "applied_tags": tags, "message_count": 2,
            "thread_metadata": {"archived": false, "locked": false},
        })
    };
    let snapshot = |posts: &[serde_json::Value]| {
        let mut server = ready::server(&serde_json::json!({
            "id": "10", "owner_id": "99", "properties": {"name": "Test"},
            "roles": [{"id": "10", "name": "@everyone", "position": 0, "permissions": bits(
                permission::VIEW_CHANNEL | permission::SEND_MESSAGES
                    | permission::READ_MESSAGE_HISTORY | permission::SEND_MESSAGES_IN_THREADS)}],
            "channels": [
                {"id": "11", "type": 0, "name": "general", "position": 0},
                {"id": "15", "type": 15, "name": "ideas", "position": 1,
                 "available_tags": [
                     {"id": "7", "name": "Bug", "emoji_id": null, "emoji_name": "🐛"},
                     {"id": "8", "name": "Idea", "emoji_id": "9", "emoji_name": "idea"},
                 ],
                 "default_reaction_emoji": {"emoji_id": null, "emoji_name": "👍"}},
            ],
            "threads": posts,
        }))
        .unwrap();
        // Read up to the joined post, which she opened; the newest she never
        // opened.
        for channel in std::sync::Arc::make_mut(&mut server.threads) {
            if let Some(thread) = channel.thread.as_deref_mut() {
                thread.joined = channel.id == "45";
            }
        }
        let server = MarkedServer::marked(server, ServerMarks::default(), |channel| ChannelMarks {
            last_read: 45,
            opened: channel.thread.is_some() && channel.id == "45",
            ..Default::default()
        });
        discord_event(Snapshot {
            status: Status::Online,
            user_id: Some("1".into()),
            servers: vec![server],
            ..Default::default()
        })
    };
    let posts = vec![
        post("40", "Welcome", "41", 2, &[]),
        post("45", "Joined", "60", 0, &["7"]),
        post("50", "Newest", "50", 0, &["8", "7"]),
    ];
    let mut app = new_application();
    app.apply(snapshot(&posts));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    let ideas = "discord:10:15".to_owned();
    let room = |id: &str| format!("discord:10:{id}");
    assert!(
        app.state
            .rooms
            .iter()
            .any(|listed| listed.id == ideas && listed.forum)
    );

    // Opening it shows its posts in place of messages: it asks for older
    // ones and for the first messages of the cards on top, pinned first.
    let effects = app.dispatch(Action::SelectRoom(ideas.clone()));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Backend(Command::Room(RoomCommand::Open(_)))))
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::ViewForum { room })) if *room == ideas
    )));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::Threads {
            room,
            query: None,
            tags,
            match_all: false,
            offset: 0,
        })) if *room == ideas && tags.is_empty()
    )));
    let asked: Vec<_> = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Backend(Command::Room(RoomCommand::Posts { posts, .. })) => Some(posts.clone()),
            _ => None,
        })
        .expect("first messages asked for");
    assert_eq!(asked, [room("40"), room("45"), room("50")]);
    assert!(app.state.room_ready);
    // A forum has no list of threads, pins or member list.
    assert_eq!(app.state.threads_channel(), None);
    assert!(!app.state.lists_members());

    let shown = app.forum_posts().unwrap();
    let names: Vec<_> = shown
        .active
        .iter()
        .map(|post| post.thread.name.as_str())
        .collect();
    assert_eq!(names, ["Welcome", "Joined", "Newest"]);
    let news: Vec<_> = shown.active.iter().map(|post| post.new).collect();
    assert_eq!(news, [false, false, true], "only one made since, unopened");
    let tags: Vec<_> = shown.active[2]
        .tags
        .iter()
        .map(|tag| tag.name.as_str())
        .collect();
    assert_eq!(tags, ["Bug", "Idea"], "in the forum's order");
    assert!(shown.active[0].thread.pinned);

    // Their first messages come; one Discord didn't answer for was deleted,
    // and nothing more is asked for.
    let starter = |text: &str| PostStarter {
        text: text.into(),
        ..Default::default()
    };
    let effects = app.apply(Event::Room(RoomEvent::Posts {
        room: ideas.clone(),
        result: Ok(vec![
            (room("40"), Some(starter("Hello"))),
            (room("45"), Some(starter("Idea"))),
        ]),
    }));
    assert!(effects.is_empty());
    let shown = app.forum_posts().unwrap();
    assert_eq!(shown.active[0].starter, Some(Some(starter("Hello"))));
    assert_eq!(shown.active[2].starter, Some(None));

    // Older posts come with their own first messages.
    app.apply(Event::Room(RoomEvent::Threads {
        room: ideas.clone(),
        query: None,
        tags: vec![],
        offset: 0,
        result: Ok((
            vec![ListedThread {
                room: room("30"),
                name: "Old".into(),
                archived: true,
                last: 30,
                ..Default::default()
            }],
            true,
        )),
        starters: vec![(room("30"), Some(starter("Long ago")))],
    }));
    let shown = app.forum_posts().unwrap();
    assert_eq!(shown.older.len(), 1);
    assert_eq!(shown.older[0].starter, Some(Some(starter("Long ago"))));
    // Scrolled near the end, the next page of older posts loads.
    assert!(
        app.dispatch(Action::Picker(PickerAction::MorePosts))
            .iter()
            .any(|effect| matches!(
                effect,
                Effect::Backend(Command::Room(RoomCommand::Threads { offset: 25, .. }))
            ))
    );

    // A post made while it shows wants its first message.
    let mut more = posts;
    more.push(post("55", "Brand new", "55", 0, &[]));
    let effects = app.apply(snapshot(&more));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::Posts { posts, .. })) if *posts == [room("55")]
    )));

    // Search pages have no marks of their own, so use the live read state.
    app.dispatch(Action::Picker(PickerAction::SearchPosts("Joined".into())));
    app.apply(Event::Room(RoomEvent::Threads {
        room: ideas,
        query: Some("Joined".into()),
        tags: vec![],
        offset: 0,
        result: Ok((
            vec![ListedThread {
                room: room("45"),
                name: "Joined".into(),
                last: 60,
                ..Default::default()
            }],
            false,
        )),
        starters: vec![],
    }));
    let found = app.forum_posts().unwrap().found.unwrap().unwrap().unwrap();
    assert!(found[0].thread.opened);
    assert!(!found[0].thread.unread);

    // Another room forgets it all.
    let effects = app.dispatch(Action::SelectRoom(room("11")));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::CloseThreads))
    )));
    assert!(app.state.forum.is_none());
}
