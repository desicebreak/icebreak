use super::*;
use icebreak_model::chat::{Attachment, Placement};

#[test]
fn failed_sends_keep_the_draft_and_newer_drafts_survive_confirmation() {
    let mut app = connected();
    assert!(matches!(
        app.dispatch(Action::SetDraft("First".into())).as_slice(),
        [
            Effect::Backend(Command::Room(RoomCommand::Typing { room: typing, typing: true })),
            Effect::Backend(Command::Room(RoomCommand::SaveDraft { room, body })),
        ] if typing == "dm" && room == "dm" && body == "First"
    ));
    assert!(app.dispatch(Action::SetDraft("First".into())).is_empty());
    assert!(matches!(
        send_command(app.dispatch(Action::Send)),
        Command::Room(RoomCommand::Send { reply: None, .. })
    ));
    assert!(app.dispatch(Action::Send).is_empty(), "one send at a time");
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: "First".into(),
        result: Err("offline"),
    }));
    assert_eq!(app.state.draft(), "First");
    assert_eq!(app.state.notice.as_deref(), Some("offline"));
    send_command(app.dispatch(Action::Send));
    app.dispatch(Action::SetDraft("Next message".into()));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: "First".into(),
        result: Ok(()),
    }));
    assert_eq!(app.state.draft(), "Next message");
    assert!(app.state.sending.is_none());
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    app.dispatch(Action::SetDraft("Other room draft".into()));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: "Next message".into(),
        result: Ok(()),
    }));
    assert_eq!(app.state.draft(), "Other room draft");
}

#[test]
fn up_in_an_empty_composer_edits_the_newest_own_message() {
    let mut app = connected();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![
            message("e:$old", true),
            message("e:$mine", true),
            message("e:$bob", false),
        ]),
    }));
    app.dispatch(Action::EditLast);
    let editing = app.state.edit().expect("editing");
    assert_eq!(editing.item, "e:$mine");
    assert_eq!(editing.text, "Body of e:$mine");
    assert_eq!(app.state.draft(), "", "the composer is left alone");
}

#[test]
fn a_reply_mentions_its_author_unless_switched_off() {
    let mut app = connected();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("e:$bob", false)]),
    }));
    app.dispatch(Action::ReplyPing(true));
    app.dispatch(Action::Reply("e:$bob".into()));
    assert!(matches!(
        app.state.compose(),
        Some(Compose::Reply { ping: true, .. })
    ));
    app.dispatch(Action::ToggleReplyPing { aside: false });
    app.dispatch(Action::SetDraft("@silent hi".into()));
    let Command::Room(RoomCommand::Send { body, options, .. }) =
        send_command(app.dispatch(Action::Send))
    else {
        unreachable!()
    };
    assert_eq!(body, "@silent hi", "Matrix has no silent messages");
    assert_eq!(
        options,
        icebreak_protocol::chat::SendOptions {
            quiet_reply: true,
            silent: false
        }
    );
}

#[test]
fn replies_and_saved_drafts_share_one_composer() {
    let mut app = connected();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("e:$bob", false), message("e:$mine", true)]),
    }));
    app.apply(Event::Room(RoomEvent::Draft {
        room: "dm".into(),
        body: "Saved earlier".into(),
    }));
    assert_eq!(app.state.draft(), "Saved earlier");
    app.dispatch(Action::SetDraft("Typed now".into()));
    app.apply(Event::Room(RoomEvent::Draft {
        room: "dm".into(),
        body: "Stale".into(),
    }));
    assert_eq!(app.state.draft(), "Typed now");

    assert!(app.dispatch(Action::Edit("e:$bob".into())).is_empty());
    assert!(app.state.edit().is_none(), "only own messages are editable");
    app.dispatch(Action::Reply("e:$bob".into()));
    assert!(matches!(app.state.compose(), Some(Compose::Reply { author, .. }) if author == "Bob"));
    assert!(matches!(
        send_command(app.dispatch(Action::Send)),
        Command::Room(RoomCommand::Send { reply: Some(item), body, .. }) if item == "e:$bob" && body == "Typed now"
    ));
    app.apply(Event::Room(RoomEvent::SendResult {
        room: "dm".into(),
        body: "Typed now".into(),
        result: Ok(()),
    }));
    assert!(app.state.compose().is_none() && app.state.draft().is_empty());
}

#[test]
fn an_edit_is_its_own_field_and_leaves_the_composer_alone() {
    let mut app = editing_app();
    app.dispatch(Action::SetDraft("Unsent".into()));
    app.dispatch(Action::Edit("e:$mine".into()));
    let editing = app.state.edit().expect("editing");
    assert_eq!(
        (editing.item.as_str(), editing.text.as_str()),
        ("e:$mine", "Body of e:$mine")
    );
    assert_eq!(app.state.draft(), "Unsent", "the composer keeps its draft");
    // Typing in either field goes to that field alone.
    assert!(
        app.dispatch(Action::SetEditText("Corrected".into()))
            .is_empty(),
        "an edit's text is not saved as a draft"
    );
    assert!(
        !app.dispatch(Action::SetDraft("Unsent too".into()))
            .is_empty()
    );
    assert_eq!(app.state.edit().unwrap().text, "Corrected");
    assert_eq!(app.state.draft(), "Unsent too");
    // Saving sends the edit's text and keeps it open until Discord has it.
    assert_eq!(
        edit_command(app.dispatch(Action::SaveEdit)),
        ("e:$mine".into(), "Corrected".into())
    );
    app.apply(Event::Room(RoomEvent::EditResult {
        room: "dm".into(),
        item: "e:$mine".into(),
        result: Err("refused".into()),
    }));
    assert_eq!(app.state.edit().expect("still open").text, "Corrected");
    assert_eq!(app.state.draft(), "Unsent too");
    app.dispatch(Action::SaveEdit);
    app.apply(Event::Room(RoomEvent::EditResult {
        room: "dm".into(),
        item: "e:$mine".into(),
        result: Ok(()),
    }));
    assert!(app.state.edit().is_none());
    assert_eq!(app.state.draft(), "Unsent too", "the draft is still there");
}

#[test]
fn cancelling_an_edit_drops_its_text_and_keeps_the_draft() {
    let mut app = editing_app();
    app.dispatch(Action::SetDraft("Unsent".into()));
    app.dispatch(Action::Edit("e:$mine".into()));
    app.dispatch(Action::SetEditText("Never saved".into()));
    assert!(app.dispatch(Action::CancelEdit).is_empty());
    assert!(app.state.edit().is_none());
    assert_eq!(app.state.draft(), "Unsent");
    // Editing again starts from the message, not from what was dropped.
    app.dispatch(Action::Edit("e:$mine".into()));
    assert_eq!(app.state.edit().unwrap().text, "Body of e:$mine");
}

#[test]
fn a_reply_and_an_edit_are_open_together() {
    let mut app = editing_app();
    app.dispatch(Action::Reply("e:$bob".into()));
    app.dispatch(Action::Edit("e:$mine".into()));
    assert!(matches!(app.state.compose(), Some(Compose::Reply { .. })));
    assert!(app.state.edit().is_some());
    app.dispatch(Action::CancelCompose);
    assert!(app.state.compose().is_none(), "cancelling the reply");
    assert!(app.state.edit().is_some(), "leaves the edit open");
    app.dispatch(Action::Reply("e:$bob".into()));
    app.dispatch(Action::SetDraft("Hi".into()));
    assert!(matches!(
        send_command(app.dispatch(Action::Send)),
        Command::Room(RoomCommand::Send { reply: Some(item), body, .. }) if item == "e:$bob" && body == "Hi"
    ));
    assert!(app.state.edit().is_some(), "sending doesn't touch the edit");
}

#[test]
fn only_one_message_is_edited_at_a_time_in_a_room() {
    let mut app = editing_app();
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("e:$one", true), message("e:$two", true)]),
    }));
    app.dispatch(Action::Edit("e:$one".into()));
    app.dispatch(Action::SetEditText("half".into()));
    app.dispatch(Action::Edit("e:$two".into()));
    let editing = app.state.edit().unwrap();
    assert_eq!(
        (editing.item.as_str(), editing.text.as_str()),
        ("e:$two", "Body of e:$two")
    );
}

#[test]
fn saving_an_edit_that_changed_nothing_just_closes_it() {
    let mut app = editing_app();
    app.dispatch(Action::Edit("e:$mine".into()));
    assert!(app.dispatch(Action::SaveEdit).is_empty(), "nothing is sent");
    assert!(app.state.edit().is_none());
}

#[test]
fn saving_an_empty_edit_asks_whether_to_delete_the_message() {
    let mut app = editing_app();
    app.dispatch(Action::Edit("e:$mine".into()));
    app.dispatch(Action::SetEditText("  \n".into()));
    assert!(app.dispatch(Action::SaveEdit).is_empty(), "nothing is sent");
    assert_eq!(app.state.confirm_delete.as_deref(), Some("e:$mine"));
    assert!(
        app.state.edit().is_some(),
        "the edit stays open behind the question"
    );
    // Keeping the message goes back to editing it.
    app.dispatch(Action::CancelDelete);
    assert!(app.state.confirm_delete.is_none());
    assert_eq!(app.state.edit().unwrap().item, "e:$mine");
    // Deleting it ends the edit with the message.
    app.dispatch(Action::SaveEdit);
    let effects = app.dispatch(Action::ConfirmDelete);
    assert!(matches!(
        effects.as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Delete { item, .. }))] if item == "e:$mine"
    ));
    assert!(app.state.edit().is_none());
}

#[test]
fn an_empty_edit_of_a_message_with_files_is_saved_not_deleted() {
    let mut app = editing_app();
    let mut with_file = message("e:$file", true);
    with_file.attachments.push(Attachment {
        name: "a.png".into(),
        description: None,
        size: None,
        image: true,
        dimensions: None,
        preview: None,
        preview_failed: false,
        placement: Placement::Message,
        from_embed: false,
        gif: None,
        spoiler: false,
        video: false,
        audio: false,
        url: None,
    });
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![with_file]),
    }));
    app.dispatch(Action::Edit("e:$file".into()));
    app.dispatch(Action::SetEditText(String::new()));
    assert_eq!(
        edit_command(app.dispatch(Action::SaveEdit)),
        ("e:$file".into(), String::new())
    );
    assert!(app.state.confirm_delete.is_none());
}

#[test]
fn an_edit_ends_with_its_message_or_its_room() {
    let mut app = editing_app();
    app.dispatch(Action::Edit("e:$mine".into()));
    app.dispatch(Action::DeleteNow("e:$mine".into()));
    assert!(
        app.state.edit().is_none(),
        "a deleted message can't be edited"
    );
}
