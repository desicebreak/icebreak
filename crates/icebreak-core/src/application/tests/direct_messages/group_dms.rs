use super::*;
use icebreak_model::chat::{ChatMember, Picture, Pixels, Role};
use icebreak_protocol::chat::PickedPicture;

#[test]
fn friends_added_to_a_dm_make_a_group_that_opens() {
    use icebreak_discord_api::service::Conversation;
    let mut app = discord_dms(vec![]);
    let dm = "discord:@me:30".to_owned();
    app.dispatch(Action::SelectRoom(dm));
    app.dispatch(Action::Place(PlaceAction::OpenAddPeople));
    let names = |app: &Application| -> Vec<String> {
        app.state
            .addable_friends()
            .iter()
            .map(|friend| friend.name.clone())
            .collect()
    };
    assert_eq!(names(&app), ["Ben", "Cara"], "Annie is here already");
    app.dispatch(Action::Place(PlaceAction::AddPeopleQuery("c".into())));
    assert_eq!(names(&app), ["Cara"]);
    assert!(
        app.dispatch(Action::Place(PlaceAction::AddPeople))
            .is_empty(),
        "nobody is chosen"
    );
    app.dispatch(Action::Place(PlaceAction::ChoosePerson("4".into())));
    app.dispatch(Action::Place(PlaceAction::ChoosePerson("3".into())));
    app.dispatch(Action::Place(PlaceAction::ChoosePerson("3".into())));
    assert_eq!(app.state.add_people.as_ref().unwrap().chosen, ["4"]);
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::AddPeople)).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::AddToGroup { room: None, users }))]
            if users == &["2", "4"]
    ));
    app.dispatch(Action::Place(PlaceAction::ChoosePerson("3".into())));
    assert_eq!(
        app.state.add_people.as_ref().unwrap().chosen,
        ["4"],
        "the choice holds while adding"
    );

    // The group opens once Discord lists it.
    app.apply(Event::People(PeopleEvent::GroupChanged(Ok(
        "discord:@me:50".into(),
    ))));
    assert!(app.state.add_people.is_none());
    let group = Conversation {
        id: "50".into(),
        name: "Annie, Cara".into(),
        group: true,
        people: 3,
        ..Default::default()
    };
    let snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&discord_dms(vec![group])).unwrap(),
    );
    app.apply(discord_event(snapshot));
    assert_eq!(app.state.selected.as_deref(), Some("discord:@me:50"));
}

#[test]
fn friends_added_to_a_group_fill_it_to_ten() {
    let mut app = discord_dms(vec![]);
    let group = "discord:@me:31".to_owned();
    app.dispatch(Action::SelectRoom(group.clone()));
    assert_eq!(app.state.group_room(), 7, "three of ten are there");
    app.dispatch(Action::Place(PlaceAction::OpenAddPeople));
    app.dispatch(Action::Place(PlaceAction::ChoosePerson("4".into())));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::AddPeople)).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::AddToGroup { room: Some(room), users }))]
            if *room == group && users == &["4"]
    ));
    app.apply(Event::People(PeopleEvent::GroupChanged(Err(
        "Could not add them: no.".into(),
    ))));
    let picker = app.state.add_people.as_ref().unwrap();
    assert!(!picker.adding);
    assert_eq!(picker.error.as_deref(), Some("Could not add them: no."));
    app.dispatch(Action::Place(PlaceAction::AddPeople));
    app.apply(Event::People(PeopleEvent::GroupChanged(Ok(group.clone()))));
    assert!(app.state.add_people.is_none());
    assert_eq!(
        app.state.selected.as_ref(),
        Some(&group),
        "the group stays open"
    );
}

#[test]
fn editing_a_group_dm_sends_only_changed_fields_and_closes_on_success() {
    let mut app = discord_dms(vec![]);
    let group = "discord:@me:31".to_owned();

    // A one-to-one DM has no Edit Group.
    app.dispatch(Action::Place(PlaceAction::OpenGroupEdit(
        "discord:@me:30".into(),
    )));
    assert!(app.state.group_edit.is_none());

    // A group without a name of its own starts with the field empty and
    // its members' names suggested, as Discord's dialog has it; it opens
    // from the group's menu without the group being open.
    assert!(
        app.state
            .menu_choices(&group)
            .contains(&MenuChoice::EditGroup)
    );
    app.dispatch(Action::Place(PlaceAction::OpenGroupEdit(group.clone())));
    let edit = app.state.group_edit.as_ref().unwrap();
    assert_eq!(edit.name, "");
    assert_eq!(edit.placeholder, "Hikers");

    // Saving with no changes closes without calling the backend.
    assert!(
        app.dispatch(Action::Place(PlaceAction::SaveGroupEdit))
            .is_empty()
    );
    assert!(app.state.group_edit.is_none());

    // Renaming and picking an icon reads the image for preview, then dispatches EditGroupDm.
    app.dispatch(Action::SelectRoom(group.clone()));
    app.dispatch(Action::Place(PlaceAction::OpenGroupEdit(group.clone())));
    app.dispatch(Action::Place(PlaceAction::GroupEditName(
        "coup d'état".into(),
    )));
    let icon_path = std::path::PathBuf::from("group.png");
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::GroupEditIcon(Some(icon_path.clone())))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::ReadGroupIcon(path)))]
            if *path == icon_path
    ));
    assert!(app.state.group_edit.as_ref().unwrap().reading_icon);
    let picked = PickedPicture {
        mime: "image/png",
        data: vec![1, 2, 3].into(),
        preview: std::sync::Arc::new(Picture {
            width: 1,
            height: 1,
            rgba: Pixels::new(1, 1, vec![0; 4]),
            animation: None,
        }),
    };
    app.apply(Event::People(PeopleEvent::GroupIconRead(
        Ok(picked.clone()),
    )));
    assert!(!app.state.group_edit.as_ref().unwrap().reading_icon);
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveGroupEdit)).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::EditGroupDm {
            room,
            name: Some(name),
            icon: Some(Some(icon)),
        }))] if *room == group
            && name == "coup d'état"
            && icon.mime == picked.mime
            && icon.data == picked.data
    ));
    assert!(app.state.group_edit.as_ref().unwrap().saving);

    // An error keeps the editor open and surfaces the message.
    app.apply(Event::People(PeopleEvent::GroupEdited(Err("nope".into()))));
    let edit = app.state.group_edit.as_ref().unwrap();
    assert!(!edit.saving);
    assert_eq!(edit.error.as_deref(), Some("nope"));

    // A successful save closes the editor.
    app.dispatch(Action::Place(PlaceAction::SaveGroupEdit));
    app.apply(Event::People(PeopleEvent::GroupEdited(Ok(()))));
    assert!(app.state.group_edit.is_none());
}

#[test]
fn closing_edit_group_with_changes_asks_to_discard_them() {
    let mut app = discord_dms(vec![]);
    let group = "discord:@me:31".to_owned();
    // Unchanged, it closes at once.
    app.dispatch(Action::Place(PlaceAction::OpenGroupEdit(group.clone())));
    app.dispatch(Action::Place(PlaceAction::CloseGroupEdit));
    assert!(app.state.group_edit.is_none());

    app.dispatch(Action::Place(PlaceAction::OpenGroupEdit(group)));
    app.dispatch(Action::Place(PlaceAction::GroupEditIcon(None)));
    app.dispatch(Action::Place(PlaceAction::CloseGroupEdit));
    let edit = app.state.group_edit.as_ref().expect("it asks first");
    assert!(edit.discarding);
    app.dispatch(Action::Place(PlaceAction::KeepEditingGroup));
    let edit = app.state.group_edit.as_ref().unwrap();
    assert!(!edit.discarding);
    assert!(matches!(edit.icon, Some(None)), "the change is kept");
    app.dispatch(Action::Place(PlaceAction::CloseGroupEdit));
    app.dispatch(Action::Place(PlaceAction::DiscardGroupEdit));
    assert!(app.state.group_edit.is_none());
}

#[test]
fn emptying_a_group_name_of_its_own_clears_it() {
    use icebreak_discord_api::service::Conversation;
    let mut app = discord_dms(vec![Conversation {
        id: "32".into(),
        name: "Weekend".into(),
        group: true,
        named: true,
        people: 3,
        avatar: Some("weekend.png".into()),
        ..Default::default()
    }]);
    let group = "discord:@me:32".to_owned();
    app.dispatch(Action::Place(PlaceAction::OpenGroupEdit(group.clone())));
    let edit = app.state.group_edit.as_ref().unwrap();
    assert_eq!(edit.name, "Weekend");
    assert_eq!(edit.placeholder, "");
    assert!(edit.has_icon);
    app.dispatch(Action::Place(PlaceAction::GroupEditName("  ".into())));
    assert!(matches!(
        app.dispatch(Action::Place(PlaceAction::SaveGroupEdit)).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::EditGroupDm {
            room,
            name: Some(name),
            icon: None,
        }))] if *room == group && name.is_empty()
    ));
}

#[test]
fn group_dm_owner_can_remove_members_and_transfer_ownership() {
    use icebreak_discord_api::service::Conversation;
    let member = |id: &str, name: &str| ChatMember {
        bot: false,
        id: id.into(),
        name: name.into(),
        username: None,
        role: Role::Member,
        avatar: None,
        decoration: None,
        nameplate: None,
        style: None,
        group: None,
        presence: None,
        color: None,
        activity: None,
        activities: Default::default(),
        roles: Default::default(),
        timed_out_until: None,
        tag: None,
        group_icon: None,
        role_icon: None,
        boosting_since: None,
        color_end: None,
    };
    let mut app = discord_dms(vec![Conversation {
        id: "32".into(),
        name: "My Crew".into(),
        group: true,
        people: 3,
        owner: Some("1".into()),
        ..Default::default()
    }]);
    let group = "discord:@me:32".to_owned();
    app.dispatch(Action::SelectRoom(group.clone()));
    app.apply(Event::People(PeopleEvent::Members {
        room: group.clone(),
        members: Ok(vec![member("1", "Me"), member("2", "Bob")]),
    }));

    // As owner, Bob's menu includes RemoveFromGroup and TransferGroupOwnership,
    // while my own menu does not.
    let choices = app.person_choices("2");
    assert!(choices.contains(&MenuChoice::RemoveFromGroup));
    assert!(choices.contains(&MenuChoice::TransferGroupOwnership));
    let own_choices = app.person_choices("1");
    assert!(!own_choices.contains(&MenuChoice::RemoveFromGroup));
    assert!(!own_choices.contains(&MenuChoice::TransferGroupOwnership));

    // Someone not in the group, such as one who wrote and left, has neither.
    assert!(
        !app.person_choices("3")
            .contains(&MenuChoice::RemoveFromGroup)
    );
    assert!(
        !app.person_choices("3")
            .contains(&MenuChoice::TransferGroupOwnership)
    );

    // Remove From Group asks nothing first, as in Discord's client, and its
    // failure shows as a notice.
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::RemoveFromGroup("2".into()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::RemoveFromGroup { room, user }))]
            if *room == group && user == "2"
    ));
    assert!(app.state.person_dialog.is_none());
    app.apply(Event::People(PeopleEvent::PersonSaved(Err(
        "Could not remove them from the group: 403".into(),
    ))));
    assert_eq!(
        app.state.notice.as_deref(),
        Some("Could not remove them from the group: 403")
    );
    assert!(
        app.dispatch(Action::Settings(SettingsAction::RemoveFromGroup(
            "3".into()
        )))
        .is_empty()
    );

    // Make Group Owner asks first, then dispatches the backend command.
    app.dispatch(Action::Settings(SettingsAction::AskPerson {
        user: "2".into(),
        ask: PersonAsk::TransferGroupOwnership,
        location: "ContextMenu",
    }));
    assert!(matches!(
        app.dispatch(Action::Settings(SettingsAction::AnswerPerson(String::new()))).as_slice(),
        [Effect::Backend(Command::People(PeopleCommand::TransferGroupOwnership { room, user }))]
            if *room == group && user == "2"
    ));
    app.apply(Event::People(PeopleEvent::PersonSaved(Ok(()))));
    assert!(app.state.person_dialog.is_none());

    // In a group owned by someone else, those choices are hidden.
    app.dispatch(Action::SelectRoom("discord:@me:31".into()));
    let other_choices = app.person_choices("2");
    assert!(!other_choices.contains(&MenuChoice::RemoveFromGroup));
    assert!(!other_choices.contains(&MenuChoice::TransferGroupOwnership));
}

#[test]
fn a_dm_search_closes_in_another_dm() {
    let mut app = discord_dms(vec![]);
    app.dispatch(Action::SelectRoom("discord:@me:30".into()));
    app.dispatch(Action::Place(PlaceAction::Search("trip".into())));
    assert_eq!(app.state.search_place().as_deref(), Some("discord:@me:30"));
    app.dispatch(Action::SelectRoom("discord:@me:31".into()));
    assert!(app.state.search.is_none());
}

#[test]
fn group_dm_fallback_avatars_are_mapped_and_requested() {
    use icebreak_discord_api::service::{Conversation, GroupMemberAvatar};
    use icebreak_discord_proto::member_list::Presence as DiscordPresence;
    let group = Conversation {
        id: "60".into(),
        name: "Escape Room".into(),
        group: true,
        people: 5,
        presence: Some(DiscordPresence::Online),
        group_avatars: Some([
            GroupMemberAvatar {
                id: "2".into(),
                name: "Annie".into(),
                avatar: "https://cdn.example/a2.png".into(),
            },
            GroupMemberAvatar {
                id: "3".into(),
                name: "Ben".into(),
                avatar: "https://cdn.example/a3.png".into(),
            },
        ]),
        ..Default::default()
    };
    let mut app = discord_dms(vec![group]);
    let room = app
        .state
        .rooms
        .iter()
        .find(|room| room.id == "discord:@me:60")
        .expect("group room");
    assert_eq!(room.avatar, None);
    assert_eq!(room.presence, Some(icebreak_model::chat::Presence::Online));
    let pair = room.group_avatars.as_ref().expect("fallback pair");
    assert_eq!(pair[0].avatar, "https://cdn.example/a2.png");
    assert_eq!(pair[1].avatar, "https://cdn.example/a3.png");

    let effects = app.dispatch(Action::SelectRoom("discord:@me:60".into()));
    let asked: Vec<String> = effects
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Backend(Command::Media(MediaCommand::Pictures(urls))) => Some(urls),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(asked.iter().any(|url| url == "https://cdn.example/a2.png"));
    assert!(asked.iter().any(|url| url == "https://cdn.example/a3.png"));
}
