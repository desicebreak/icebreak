use super::*;
#[cfg(feature = "plugins")]
use icebreak_model::chat::Staged;
use icebreak_model::chat::{MAX_FILES, Refusal};

#[test]
fn files_wait_in_the_composer_until_sent() {
    let folder = tempfile::tempdir().unwrap();
    let file = |name: &str, size: u64| {
        let path = folder.path().join(name);
        std::fs::File::create(&path).unwrap().set_len(size).unwrap();
        path
    };
    let (picture, notes) = (file("cat.png", 3), file("notes.txt", 2048));
    let big = file("big.mov", 51 * 1024 * 1024);
    let mut app = connected();
    assert!(!app.state.can_send(), "nothing to send yet");
    app.dispatch(Action::Stage(vec![picture.clone(), big, notes.clone()]));
    let staged: Vec<_> = app
        .state
        .staged()
        .iter()
        .map(|file| (file.name.as_str(), file.image))
        .collect();
    assert_eq!(staged, [("cat.png", true), ("notes.txt", false)]);
    assert_eq!(
        app.state.notice.as_deref(),
        Some("big.mov is 51 MB; files here can be up to 50 MB.")
    );
    app.dispatch(Action::Unstage(1));
    app.dispatch(Action::Stage(vec![notes.clone()]));
    assert!(app.state.can_send(), "files alone make a message");
    let Command::Room(RoomCommand::Send { body, files, .. }) =
        send_command(app.dispatch(Action::Send))
    else {
        unreachable!()
    };
    assert_eq!(
        (body.as_str(), files),
        ("", vec![picture.clone().into(), notes.clone().into()])
    );
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body,
        result: Ok(()),
    }));
    assert!(
        app.state.staged().is_empty(),
        "sent files leave the composer"
    );
    // Only a network with spoilers marks files as them.
    app.dispatch(Action::Stage(vec![picture.clone(), notes]));
    app.dispatch(Action::ToggleSpoiler(0));
    assert!(
        !app.state.staged()[0].spoiler,
        "Matrix has no spoiler files"
    );
    let room = app
        .state
        .rooms
        .iter_mut()
        .map(Arc::make_mut)
        .find(|room| room.id == "dm")
        .unwrap();
    room.capabilities = Network::Discord.capabilities();
    app.dispatch(Action::ToggleSpoiler(1));
    app.dispatch(Action::ToggleSpoiler(1));
    app.dispatch(Action::ToggleSpoiler(0));
    let Command::Room(RoomCommand::Send { files, .. }) = send_command(app.dispatch(Action::Send))
    else {
        unreachable!()
    };
    let spoilers: Vec<_> = files.iter().map(|file| file.spoiler).collect();
    assert_eq!(spoilers, [true, false]);
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: String::new(),
        result: Ok(()),
    }));
    app.dispatch(Action::Stage(vec![picture.clone(); MAX_FILES + 1]));
    assert_eq!(app.state.staged().len(), MAX_FILES);
    assert_eq!(
        app.state.notice.as_deref(),
        Some("A message carries up to 10 files.")
    );
    assert!(!app.state.can_attach());
    app.state.notice = None;
    app.dispatch(Action::Stage(vec![picture]));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("A message carries up to 10 files."),
        "a paste into a full message says why it's refused"
    );
}

#[test]
fn a_drop_is_refused_whole_as_discords_client_refuses_it() {
    let folder = tempfile::tempdir().unwrap();
    let file = |name: &str, size: u64| {
        let path = folder.path().join(name);
        std::fs::File::create(&path).unwrap().set_len(size).unwrap();
        path
    };
    let (picture, big) = (file("cat.png", 3), file("big.mov", 51 * 1024 * 1024));
    let mut app = connected();
    assert_eq!(app.state.drop_refusal(std::slice::from_ref(&picture)), None);
    let refusal = app.state.drop_refusal(&[picture.clone(), big]).unwrap();
    assert_eq!(
        (refusal.title(), refusal.help()),
        (
            "Your files are too powerful",
            "Max file size is 50.00 MB please.".into()
        )
    );
    let refusal = app
        .state
        .drop_refusal(&[picture.clone(), folder.path().into()])
        .unwrap();
    assert_eq!(refusal, Refusal::Invalid, "a folder isn't a file");
    assert_eq!(app.state.drop_refusal(&[]), Some(Refusal::Invalid));
    // The files already waiting count.
    app.dispatch(Action::Stage(vec![picture.clone(); 4]));
    assert_eq!(app.state.drop_refusal(&vec![picture.clone(); 6]), None);
    let refusal = app.state.drop_refusal(&vec![picture; 7]).unwrap();
    assert_eq!(
        (refusal.title(), refusal.help()),
        (
            "Too many uploads!",
            "You can only upload 10 files at a time!".into()
        )
    );
}

#[test]
fn uploads_name_their_destination_as_discord_does() {
    let mut app = connected();
    fn room(app: &mut Application) -> &mut ChatRoom {
        let id = app.state.selected.clone().unwrap();
        app.state
            .rooms
            .iter_mut()
            .map(Arc::make_mut)
            .find(|room| room.id == id)
            .unwrap()
    }
    room(&mut app).name = "Sam".into();
    room(&mut app).direct = true;
    room(&mut app).members = 2;
    room(&mut app).person = Some("sam".into());
    assert_eq!(app.state.upload_destination(), "@Sam");
    room(&mut app).members = 3;
    assert_eq!(app.state.upload_destination(), "Sam", "a group DM");
    room(&mut app).direct = false;
    assert_eq!(app.state.upload_destination(), "#Sam");
    room(&mut app).parent = Some("general".into());
    assert_eq!(app.state.upload_destination(), "\"Sam\"", "a thread");
}

#[test]
fn attaching_files_respects_attach_files_permission() {
    use icebreak_discord_api::service::{Snapshot, Status};
    use icebreak_discord_proto::{
        marked::MarkedServer,
        ready::{
            Channel, Overwrite, Server,
            permission::{ATTACH_FILES, READ_MESSAGE_HISTORY, SEND_MESSAGES, VIEW_CHANNEL},
        },
    };
    let folder = tempfile::tempdir().unwrap();
    let image = folder.path().join("pic.png");
    std::fs::File::create(&image).unwrap().set_len(8).unwrap();
    let base = VIEW_CHANNEL | SEND_MESSAGES | READ_MESSAGE_HISTORY;
    let mut app = connected();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer::from(Server {
            id: "10".into(),
            name: "Test".into(),
            roles: std::collections::HashMap::from([("10".to_owned(), base | ATTACH_FILES)]).into(),
            text_channels: vec![
                Channel {
                    id: "21".into(),
                    name: "with-files".into(),
                    ..Default::default()
                },
                Channel {
                    id: "22".into(),
                    name: "no-files".into(),
                    overwrites: std::sync::Arc::new(vec![Overwrite {
                        id: "10".into(),
                        member: false,
                        allow: 0,
                        deny: ATTACH_FILES,
                    }]),
                    ..Default::default()
                },
            ],
            ..Default::default()
        })],
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:21".into()));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:21".into(),
        messages: timeline(vec![]),
    }));
    assert!(app.state.can_attach());
    app.dispatch(Action::Stage(vec![image.clone()]));
    assert_eq!(app.state.staged().len(), 1);

    app.dispatch(Action::SelectRoom("discord:10:22".into()));
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "discord:10:22".into(),
        messages: timeline(vec![]),
    }));
    assert!(app.state.can_write(), "text messages still allowed");
    assert!(
        !app.state.can_attach(),
        "file attachments blocked without ATTACH_FILES"
    );
    app.dispatch(Action::Stage(vec![image]));
    assert!(
        app.state.staged().is_empty(),
        "staging refuses files without ATTACH_FILES"
    );
}

#[test]
fn a_slowmode_waits_after_a_message_and_holds_one_sent_too_soon() {
    let mut app = connected();
    let slowmode = |app: &mut Application, slowmode: u32, slowed: bool| {
        let room = app
            .state
            .rooms
            .iter_mut()
            .find(|room| room.id == "dm")
            .expect("the room");
        let room = Arc::make_mut(room);
        room.slowmode = slowmode;
        room.slowed = slowed;
    };
    let sent = |app: &mut Application| {
        app.dispatch(Action::SetDraft("Hi".into()));
        send_command(app.dispatch(Action::Send));
        app.apply(Event::Room(RoomEvent::SendResult {
            room: "dm".into(),
            body: "Hi".into(),
            result: Ok(()),
        }));
    };
    let now = icebreak_text::clock::now_ms();
    // One who may bypass it doesn't wait.
    slowmode(&mut app, 30, false);
    sent(&mut app);
    assert_eq!(app.state.slowmode_wait("dm", now), 0);
    // One held by it waits its 30 seconds, as Discord's client guesses.
    slowmode(&mut app, 30, true);
    sent(&mut app);
    let wait = app.state.slowmode_wait("dm", now);
    assert!((30_000..=31_000).contains(&wait), "{wait}");
    // A message sent meanwhile stays in the composer, held back.
    app.dispatch(Action::SetDraft("Too soon".into()));
    assert!(app.dispatch(Action::Send).is_empty());
    assert_eq!(app.state.draft(), "Too soon");
    assert_eq!(app.state.slowmode_held, 1);
    // Once it's over, or the slowmode is lifted, it goes.
    assert_eq!(app.state.slowmode_wait("dm", now + 31_000), 0);
    slowmode(&mut app, 0, false);
    assert!(matches!(
        send_command(app.dispatch(Action::Send)),
        Command::Room(RoomCommand::Send { .. })
    ));
}

/// A plugin that held a file says what goes: the file it wrote under a new
/// name, or nothing and a link the composer takes after what is typed.
#[cfg(feature = "plugins")]
#[test]
fn a_held_upload_stages_what_its_plugin_finished_with() {
    let mut app = connected();
    app.dispatch(Action::SetDraft("look".into()));
    let folder = tempfile::tempdir().expect("a folder");
    let picked = folder.path().join("cat.png");
    std::fs::write(&picked, b"png").expect("a file");
    let staged = Staged::read(picked, 1024).expect("a file to stage");
    app.pending_uploads.insert(1, ("dm".into(), staged.clone()));
    app.pending_uploads.insert(2, ("dm".into(), staged));

    let written = folder.path().join("written");
    std::fs::write(&written, b"webp!").expect("its file");
    app.plugins_upload_finished(1, Some((written.clone(), 5)), "cat.webp".into(), None);
    let files = &app.state.staged["dm"];
    assert_eq!(files.len(), 1);
    assert_eq!(
        (files[0].path.as_path(), files[0].size),
        (written.as_path(), 5)
    );
    assert_eq!(files[0].name, "cat.webp");
    assert!(files[0].image);

    app.plugins_upload_finished(
        2,
        None,
        "cat.png".into(),
        Some("https://f.example/c".into()),
    );
    assert_eq!(app.state.staged["dm"].len(), 1, "nothing more goes");
    assert_eq!(app.state.draft(), "look https://f.example/c");
    let Command::Room(RoomCommand::Send { files, .. }) = send_command(app.dispatch(Action::Send))
    else {
        unreachable!()
    };
    assert_eq!(files[0].name, "cat.webp");
    assert_eq!(files[0].path, written);
}

/// An edit keeps mentioning someone the message mentioned even when they're
/// no longer among the people to suggest (they left the server): their
/// `@Name` goes back as `<@id>`, not as plain text. A name that only starts
/// the same is left alone.
#[test]
fn an_edit_keeps_mentions_of_people_no_longer_suggested() {
    use icebreak_text::mention::{Mentioned, Target};
    let room = "discord:10:11";
    let mut app = discord_server();
    app.dispatch(Action::Open(room.into()));
    let mut mine = message("d:5", true);
    mine.body = "hi @Gone".into();
    mine.mentions = vec![Mentioned {
        text: "@Gone".into(),
        target: Target::User("42".into()),
        color: None,
        at: vec![3],
    }];
    app.apply(Event::Room(RoomEvent::Timeline {
        room: room.into(),
        messages: timeline(vec![mine]),
    }));
    app.dispatch(Action::Edit("d:5".into()));
    app.dispatch(Action::SetEditText("hi @Gone and @Gonzo".into()));
    assert_eq!(
        edit_command(app.dispatch(Action::SaveEdit)),
        ("d:5".into(), "hi <@42> and @Gonzo".into())
    );
}

/// Two people the message mentioned under the same name (unknown people
/// both show as `@Discord user`) can't be told apart in the edit's text, so
/// neither is turned into a mention: the edit mustn't send `<@1>` twice.
#[test]
fn an_edit_leaves_a_name_two_mentioned_people_share_as_text() {
    use icebreak_text::mention::{Mentioned, Target};
    let room = "discord:10:11";
    let mut app = discord_server();
    app.dispatch(Action::Open(room.into()));
    let mut mine = message("d:6", true);
    mine.body = "@Discord user and @Discord user".into();
    mine.mentions = ["1", "2"]
        .into_iter()
        .zip([0, 19])
        .map(|(id, at)| Mentioned {
            text: "@Discord user".into(),
            target: Target::User(id.into()),
            color: None,
            at: vec![at],
        })
        .collect();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: room.into(),
        messages: timeline(vec![mine]),
    }));
    app.dispatch(Action::Edit("d:6".into()));
    app.dispatch(Action::SetEditText(
        "@Discord user and @Discord user!".into(),
    ));
    let (_, body) = edit_command(app.dispatch(Action::SaveEdit));
    assert_eq!(body, "@Discord user and @Discord user!");
}

#[test]
fn a_staged_files_name_and_alt_text_go_with_it() {
    use icebreak_app_state::action::{StagedEdit, StagedIn};
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("cat.png");
    std::fs::write(&path, "cat").unwrap();
    let mut app = connected();
    app.dispatch(Action::Stage(vec![path]));
    let write = |app: &mut Application, edit| {
        app.dispatch(Action::EditStaged {
            within: StagedIn::Channel,
            index: 0,
            edit,
        });
    };
    write(&mut app, StagedEdit::Description("A cat".into()));
    assert_eq!(app.state.staged()[0].description, "", "Matrix keeps none");
    for room in &mut app.state.rooms {
        Arc::make_mut(room).capabilities = Network::Discord.capabilities();
    }
    write(&mut app, StagedEdit::Description("é".repeat(1100)));
    assert_eq!(app.state.staged()[0].description.chars().count(), 1024);
    write(&mut app, StagedEdit::Description(" A cat ".into()));
    write(&mut app, StagedEdit::Name(" ".into()));
    let Command::Room(RoomCommand::Send { files, .. }) = send_command(app.dispatch(Action::Send))
    else {
        unreachable!()
    };
    assert_eq!(files[0].name, "cat.png", "an empty name is the file's own");
    assert_eq!(files[0].description.as_deref(), Some("A cat"));
}
