use super::*;

#[test]
fn a_forum_post_needs_a_title_a_message_and_a_tag_the_forum_requires() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{self, permission};
    let backend = |effects: Vec<Effect>| -> Vec<Command> {
        effects
            .into_iter()
            .filter_map(|effect| match effect {
                Effect::Backend(command) => Some(command),
                _ => None,
            })
            .collect()
    };
    let folder = tempfile::tempdir().unwrap();
    let crash = folder.path().join("crash.png");
    std::fs::File::create(&crash).unwrap().set_len(3).unwrap();
    let server = ready::server(&serde_json::json!({
        "id": "10", "owner_id": "99", "properties": {"name": "Test"},
        "roles": [{"id": "10", "name": "@everyone", "position": 0, "permissions": (
            permission::VIEW_CHANNEL | permission::SEND_MESSAGES | permission::ATTACH_FILES
                | permission::READ_MESSAGE_HISTORY).to_string()}],
        "channels": [
            {"id": "11", "type": 0, "name": "general", "position": 0},
            {"id": "15", "type": 15, "name": "ideas", "position": 1, "flags": 16,
             "available_tags": [
                 {"id": "7", "name": "Bug", "emoji_id": null, "emoji_name": "🐛"},
                 {"id": "8", "name": "Idea", "emoji_id": null, "emoji_name": "💡"},
                 {"id": "9", "name": "Done", "moderated": true, "emoji_id": null, "emoji_name": "✅"},
             ]},
        ],
    }))
    .unwrap();
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer::from(server)],
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    let ideas = "discord:10:15".to_owned();
    app.dispatch(Action::SelectRoom(ideas.clone()));
    assert!(app.can_post(), "Send Messages is enough");
    // A moderated tag is for those who manage threads.
    let tags: Vec<_> = app
        .post_tags(&ideas)
        .into_iter()
        .map(|tag| tag.id)
        .collect();
    assert_eq!(tags, ["7", "8"]);

    app.dispatch(Action::Picker(PickerAction::NewPost));
    let error = |app: &Application| app.state.new_post().and_then(|post| post.error.clone());
    assert!(backend(app.dispatch(Action::Picker(PickerAction::CreatePost))).is_empty());
    assert_eq!(error(&app).as_deref(), Some("A title is required"));

    // A title is one line of at most 100 characters.
    app.dispatch(Action::Picker(PickerAction::WriteNewPost {
        title: Some(format!("Crash\n{}", "x".repeat(120))),
        body: None,
    }));
    let title = app.state.new_post().unwrap().title.clone();
    assert!(title.starts_with("Crash x") && title.chars().count() == POST_TITLE_LIMIT);
    app.dispatch(Action::Picker(PickerAction::WriteNewPost {
        title: Some("Crash when pasting".into()),
        body: None,
    }));
    assert!(backend(app.dispatch(Action::Picker(PickerAction::CreatePost))).is_empty());
    assert_eq!(error(&app).as_deref(), Some("A message is required"));

    // A file is a message too, and the forum requires a tag.
    app.dispatch(Action::Stage(vec![crash.clone()]));
    assert!(backend(app.dispatch(Action::Picker(PickerAction::CreatePost))).is_empty());
    assert_eq!(
        error(&app).as_deref(),
        Some("A tag is required to create a post in this channel")
    );
    for tag in ["9", "8", "7", "8"] {
        app.dispatch(Action::Picker(PickerAction::TogglePostTag(tag.into())));
    }
    assert_eq!(app.state.new_post().unwrap().tags, ["7"]);
    app.dispatch(Action::Picker(PickerAction::WriteNewPost {
        title: None,
        body: Some("It closes.\n".into()),
    }));
    let posted = backend(app.dispatch(Action::Picker(PickerAction::CreatePost)));
    assert!(matches!(
        posted.as_slice(),
        [Command::Room(RoomCommand::PostInForum { room, title, tags, body, files })]
            if *room == ideas && title == "Crash when pasting" && tags == &["7"]
                && body == "It closes." && files.len() == 1 && files[0].path == crash
    ));
    // Nothing changes while it's on its way, and a refusal says why.
    app.dispatch(Action::Picker(PickerAction::TogglePostTag("8".into())));
    assert_eq!(app.state.new_post().unwrap().tags, ["7"]);
    app.apply(Event::Room(RoomEvent::ForumPosted {
        room: ideas.clone(),
        result: Err("Couldn't create the post: Missing Access".into()),
    }));
    assert!(!app.state.new_post().unwrap().posting);
    assert!(error(&app).is_some_and(|error| error.contains("Missing Access")));

    // Once made, the form and its files go.
    assert_eq!(
        backend(app.dispatch(Action::Picker(PickerAction::CreatePost))).len(),
        1
    );
    app.apply(Event::Room(RoomEvent::ForumPosted {
        room: ideas.clone(),
        result: Ok("discord:10:70".into()),
    }));
    assert!(app.state.new_post.is_none());
    assert!(app.state.staged().is_empty());

    // What was written stays while another room shows, and closing asks
    // first.
    app.dispatch(Action::Picker(PickerAction::NewPost));
    app.dispatch(Action::Picker(PickerAction::WriteNewPost {
        title: Some("Later".into()),
        body: None,
    }));
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    assert!(app.state.new_post().is_none());
    app.dispatch(Action::SelectRoom(ideas));
    assert_eq!(app.state.new_post().unwrap().title, "Later");
    app.dispatch(Action::Picker(PickerAction::CloseNewPost));
    assert!(app.state.new_post().unwrap().leaving);
    app.dispatch(Action::Picker(PickerAction::StayInNewPost));
    assert!(!app.state.new_post().unwrap().leaving);
    app.dispatch(Action::Picker(PickerAction::LeaveNewPost));
    assert!(app.state.new_post.is_none());

    // Files dropped on the forum open the form.
    app.dispatch(Action::Stage(vec![crash]));
    assert!(app.state.new_post().is_some());
    assert_eq!(app.state.staged().len(), 1);
}

#[test]
fn a_forum_sorts_filters_by_tag_and_switches_to_gallery() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::ready::{self, permission};
    let bits = |bits: u64| bits.to_string();
    let post = |id: &str, name: &str, last: &str, flags: u64, tags: &[&str]| {
        serde_json::json!({
            "id": id, "type": 11, "name": name, "parent_id": "15", "guild_id": "10",
            "last_message_id": last, "flags": flags, "applied_tags": tags, "message_count": 1,
            "thread_metadata": {"archived": false, "locked": false},
        })
    };
    let server = ready::server(&serde_json::json!({
        "id": "10", "owner_id": "99", "properties": {"name": "Test"},
        "roles": [{"id": "10", "name": "@everyone", "position": 0, "permissions": bits(
            permission::VIEW_CHANNEL | permission::SEND_MESSAGES
                | permission::READ_MESSAGE_HISTORY | permission::SEND_MESSAGES_IN_THREADS)}],
        "channels": [
            {"id": "15", "type": 15, "name": "ideas", "position": 0,
             "default_forum_layout": 2,
             "available_tags": [
                 {"id": "7", "name": "Bug", "emoji_id": null, "emoji_name": "🐛"},
                 {"id": "8", "name": "Idea", "emoji_id": null, "emoji_name": "💡"},
             ]},
            {"id": "16", "type": 16, "name": "gallery", "position": 1},
        ],
        "threads": [
            post("40", "Pinned", "41", 2, &["7"]),
            post("45", "OlderActive", "90", 0, &["7"]),
            post("55", "NewerPost", "55", 0, &["7", "8"]),
        ],
    }))
    .unwrap();
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer::from(server)],
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    let ideas = "discord:10:15".to_owned();
    app.dispatch(Action::SelectRoom(ideas.clone()));

    // Default forum layout 2 opens in gallery mode, sorted by latest activity.
    assert!(app.state.forum().unwrap().gallery);
    let names = |app: &Application| {
        app.forum_posts()
            .unwrap()
            .active
            .into_iter()
            .map(|post| post.thread.name)
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&app), ["Pinned", "OlderActive", "NewerPost"]);

    // Sorting by when they were made puts NewerPost (id 55) ahead of
    // OlderActive (id 45), without asking again: Discord's client asks for
    // the older posts the same way and sorts them itself.
    assert!(
        app.dispatch(Action::Picker(PickerAction::SetForumSort(true)))
            .is_empty()
    );
    assert_eq!(names(&app), ["Pinned", "NewerPost", "OlderActive"]);

    // A tag keeps the posts with it, and the older ones come again with it.
    let asked = |effects: &[Effect], wanted: &[&str]| {
        effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::Backend(Command::Room(RoomCommand::Threads {
                    room,
                    query: None,
                    tags,
                    match_all: false,
                    offset: 0,
                })) if *room == ideas && tags == wanted
            )
        })
    };
    let effects = app.dispatch(Action::Picker(PickerAction::ToggleForumTag("8".into())));
    assert!(asked(&effects, &["8"]));
    assert_eq!(names(&app), ["NewerPost"]);
    // Two keep those with some of them, as the forum's tag setting says by
    // default.
    let effects = app.dispatch(Action::Picker(PickerAction::ToggleForumTag("7".into())));
    assert!(asked(&effects, &["8", "7"]));
    assert_eq!(names(&app), ["Pinned", "NewerPost", "OlderActive"]);
    app.dispatch(Action::Picker(PickerAction::ToggleForumTag("7".into())));

    // A search shows: a tag picked searches again, and the older posts come
    // again too, for when the search is gone.
    app.dispatch(Action::Picker(PickerAction::SearchPosts("Newer".into())));
    let effects = app.dispatch(Action::Picker(PickerAction::ToggleForumTag("7".into())));
    assert!(asked(&effects, &["8", "7"]));
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Backend(Command::Room(RoomCommand::Threads { query: Some(query), .. }))
            if query == "Newer"
    )));
    app.dispatch(Action::Picker(PickerAction::SearchPosts(String::new())));

    // Clear shows every post again and asks for the older ones without tags.
    let effects = app.dispatch(Action::Picker(PickerAction::ClearForumTags));
    assert!(asked(&effects, &[]));
    assert_eq!(names(&app), ["Pinned", "NewerPost", "OlderActive"]);

    // A regular forum can switch between gallery and list view.
    app.dispatch(Action::Picker(PickerAction::SetForumGallery(false)));
    assert!(!app.state.forum().unwrap().gallery);

    // A media channel (type 16) opens in gallery layout and ignores list view.
    app.dispatch(Action::SelectRoom("discord:10:16".into()));
    assert!(app.state.forum().unwrap().gallery);
    app.dispatch(Action::Picker(PickerAction::SetForumGallery(false)));
    assert!(app.state.forum().unwrap().gallery);
}
