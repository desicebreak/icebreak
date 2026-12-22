use super::*;
use icebreak_model::chat::{Card, Delivery};

#[test]
fn typing_shows_for_the_open_conversation() {
    let mut app = connected();
    // The line as it reads, with each name in brackets: names are strong.
    let typing = |app: &mut Application, room: &str, names: &[&str]| {
        app.apply(Event::Room(RoomEvent::Typing {
            room: room.into(),
            names: names.iter().map(|name| (*name).to_owned()).collect(),
        }));
        app.state
            .typing_line()
            .into_iter()
            .map(|(piece, name)| {
                if name {
                    format!("[{piece}]")
                } else {
                    piece.to_owned()
                }
            })
            .collect::<String>()
    };
    assert_eq!(typing(&mut app, "dm", &["Sam"]), "[Sam] is typing...");
    assert_eq!(
        typing(&mut app, "dm", &["Sam", "Riley"]),
        "[Sam] and [Riley] are typing..."
    );
    assert_eq!(
        typing(&mut app, "dm", &["A", "B", "C"]),
        "[A], [B] and [C] are typing..."
    );
    assert_eq!(
        typing(&mut app, "dm", &["A", "B", "C", "D"]),
        "[Several people] are typing..."
    );
    // Too long for the strip, Discord's says "Multiple people" for one to
    // three, and never for "Several people".
    assert!(app.state.typing_line_short().is_none());
    typing(&mut app, "dm", &["A", "B", "C"]);
    assert_eq!(
        app.state.typing_line_short(),
        Some([("Multiple people", true), (" are typing...", false)])
    );
    typing(&mut app, "dm", &["A", "B", "C", "D"]);
    // Typing elsewhere doesn't show here.
    assert_eq!(
        typing(&mut app, "games", &["Sam"]),
        "[Several people] are typing..."
    );
    assert_eq!(typing(&mut app, "dm", &[]), "");
    // Clearing the draft says this account stopped.
    app.dispatch(Action::SetDraft("Hi".into()));
    assert!(matches!(
        app.dispatch(Action::SetDraft(String::new())).as_slice(),
        [
            Effect::Backend(Command::Room(RoomCommand::Typing { typing: false, .. })),
            ..
        ]
    ));
}

#[test]
fn typing_in_a_dm_marks_its_row_until_the_typers_stop() {
    let mut app = connected();
    // Matrix says who types only in the open room.
    app.dispatch(Action::SelectRoom("dm".into()));
    assert_eq!(app.state.selected.as_deref(), Some("dm"));
    let group = "discord:@me:31";
    // A Discord DM by its id, a Matrix DM, and neither a Discord server's
    // channel nor a Matrix room that isn't a DM.
    typing_in(&mut app, group, &["Sam"]);
    typing_in(&mut app, "dm", &["Bob"]);
    typing_in(&mut app, "discord:10:11", &["Ann"]);
    typing_in(&mut app, "general", &["Bob"]);
    assert_eq!(typing_dms(&app), [group, "dm"]);
    // A group DM stays marked while any of its typers is left.
    typing_in(&mut app, group, &["Riley", "Sam"]);
    typing_in(&mut app, group, &["Riley"]);
    assert_eq!(typing_dms(&app), [group, "dm"]);
    // The backend says nobody types once the last stops or times out.
    typing_in(&mut app, group, &[]);
    typing_in(&mut app, "dm", &[]);
    assert!(typing_dms(&app).is_empty());
    // This account's own typing goes to the network and marks nothing:
    // the backends never name this account among the typers.
    assert!(matches!(
        app.dispatch(Action::SetDraft("Hi".into())).as_slice(),
        [
            Effect::Backend(Command::Room(RoomCommand::Typing { typing: true, .. })),
            ..
        ]
    ));
    assert!(typing_dms(&app).is_empty());
}

#[test]
fn a_discord_dms_typing_outlives_a_room_switch_and_a_matrix_ones_doesnt() {
    let mut app = connected();
    app.dispatch(Action::SelectRoom("dm".into()));
    let discord = "discord:@me:30";
    typing_in(&mut app, discord, &["Sam"]);
    typing_in(&mut app, "dm", &["Bob"]);
    // Discord says who types in every channel, Matrix only in the open one.
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    app.dispatch(Action::SelectRoom("general".into()));
    assert_eq!(app.state.selected.as_deref(), Some("general"));
    assert_eq!(typing_dms(&app), [discord]);
    // Discord's stop still comes for a DM that isn't open.
    typing_in(&mut app, discord, &[]);
    assert!(typing_dms(&app).is_empty());
}

#[test]
fn a_matrix_dms_typing_goes_as_its_room_closes_and_a_late_word_marks_nothing() {
    let mut app = connected();
    app.dispatch(Action::SelectRoom("dm".into()));
    typing_in(&mut app, "dm", &["Bob"]);
    assert_eq!(typing_dms(&app), ["dm"]);
    // The Friends screen closes the room with none opening after it, and
    // Matrix stops saying who types there: no word that Bob stopped comes.
    app.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Friends,
    )));
    assert_eq!(app.state.selected, None);
    assert!(typing_dms(&app).is_empty());
    // A word Matrix sent before it stopped, arriving late, marks nothing.
    typing_in(&mut app, "dm", &["Bob"]);
    assert!(typing_dms(&app).is_empty());
}

#[test]
fn signing_out_of_discord_forgets_who_types_there() {
    let mut app = connected();
    app.dispatch(Action::SelectRoom("dm".into()));
    let discord = "discord:@me:30";
    typing_in(&mut app, discord, &["Sam"]);
    typing_in(&mut app, "discord:10:11", &["Ann"]);
    typing_in(&mut app, "dm", &["Bob"]);
    // The session whose timers would end them is gone, so they go with
    // it, as Discord's own list of typers empties when it connects. The
    // same DM under the next account starts with nobody typing.
    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    assert_eq!(typing_dms(&app), ["dm"]);
    assert_eq!(app.state.typing.keys().collect::<Vec<_>>(), ["dm"]);
}

#[test]
fn members_belong_to_the_selected_text_room() {
    let mut app = connected();
    assert!(!app.state.lists_members(), "one-to-one DMs list no members");
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("friends".into()),
    )));
    assert!(app.state.lists_members() && app.state.members.is_none());
    let member = ChatMember {
        bot: false,
        id: "@bob:test".into(),
        name: "Bob".into(),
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
    app.apply(Event::People(PeopleEvent::Members {
        room: "games".into(),
        members: Ok(vec![member.clone()]),
    }));
    assert!(
        app.state.members.is_none(),
        "another room's members are stale"
    );
    app.apply(Event::People(PeopleEvent::Members {
        room: "general".into(),
        members: Ok(vec![member]),
    }));
    assert!(matches!(&app.state.members, Some(Ok(members)) if members.len() == 1));
    let late = "Discord didn't send this channel's member list.";
    app.apply(Event::People(PeopleEvent::Members {
        room: "general".into(),
        members: Err(late),
    }));
    assert!(
        matches!(&app.state.members, Some(Ok(members)) if members.len() == 1),
        "the list that came stays"
    );
    app.dispatch(Action::SelectRoom("games".into()));
    assert!(app.state.members.is_none());
    app.apply(Event::People(PeopleEvent::Members {
        room: "games".into(),
        members: Err(late),
    }));
    assert_eq!(app.state.members, Some(Err(late)), "loading ends");
    app.dispatch(Action::Open("lounge".into()));
    assert!(!app.state.lists_members());

    let mut preview = new_application();
    preview.dispatch(Action::Preview);
    let Some(Ok(members)) = &preview.state.members else {
        panic!("the preview lists sample members");
    };
    assert_eq!(members[0].role, Role::Admin);
    assert_eq!(
        members.len() as u64,
        preview.state.selected_room().unwrap().members
    );
}

#[test]
fn frequent_reactions_follow_use_and_fill_with_defaults() {
    let mut app = new_application();
    app.dispatch(Action::Preview);
    assert_eq!(app.frequent_reactions(3), ["👍", "❤️", "😂"]);
    let item = app.state.messages[0].item.clone();
    for key in ["🔥", "🔥", "👀"] {
        app.dispatch(Action::React {
            item: item.clone(),
            key: key.into(),
        });
        // Removing a reaction is not a use.
        if key == "🔥" {
            app.dispatch(Action::React {
                item: item.clone(),
                key: key.into(),
            });
        }
    }
    assert_eq!(app.frequent_reactions(4), ["🔥", "👀", "👍", "❤️"]);
    app.dispatch(Action::Logout);
    assert_eq!(
        app.frequent_reactions(1),
        ["🔥"],
        "counts outlive the session"
    );
    let mut next = new_application();
    next.remember_reaction_uses(app.reaction_uses().clone());
    assert_eq!(next.frequent_reactions(2), ["🔥", "👀"]);
}

#[test]
fn discord_rooms_offer_the_accounts_reactions_as_discord_does() {
    let mut app = new_application();
    app.state.selected = Some("discord:1:2".into());
    // Discord seeds an account that never reacted with 100 and thumbs up
    // and down counted twice.
    assert_eq!(app.frequent_reactions(3), ["💯", "👍", "👎"]);
    app.state.discord_mut().emojis.reactions = vec!["sob".into(), "skull".into()];
    assert_eq!(
        app.frequent_reactions(3),
        ["😭", "💀", "💯"],
        "then Discord's own fill"
    );
    // A custom emoji this account can't reach, and one this device used,
    // would be empty squares: they're left out.
    app.state
        .discord_mut()
        .emojis
        .reactions
        .insert(0, "4242".into());
    // So would a newer emoji no font has.
    app.emoji_drawn = Some(|glyph| glyph != "🫩");
    app.remember_reaction_uses(HashMap::from([
        ("gone:4243".into(), 9),
        ("🔥".into(), 2),
        ("🫩".into(), 5),
    ]));
    assert_eq!(app.frequent_reactions(4), ["😭", "💀", "🔥", "💯"]);
    // Outside Discord, this device's reactions and the old defaults.
    app.state.selected = Some("!room:matrix.org".into());
    assert_eq!(app.frequent_reactions(3), ["🔥", "👍", "❤️"]);
}

#[test]
fn blocked_messages_can_leave_the_timeline_and_come_back() {
    let mut app = connected();
    let blocked = ChatMessage {
        blocked: true,
        ..message("e:$troll", false)
    };
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("e:$bob", false), blocked]),
    }));
    let items = |app: &Application| -> Vec<String> {
        app.state
            .messages
            .iter()
            .map(|message| message.item.clone())
            .collect()
    };
    assert_eq!(items(&app), ["e:$bob", "e:$troll"], "collapsed, not hidden");
    app.dispatch(Action::HideBlocked(true));
    assert_eq!(items(&app), ["e:$bob"]);
    app.dispatch(Action::HideBlocked(false));
    assert_eq!(items(&app), ["e:$bob", "e:$troll"]);
}

#[test]
fn pinning_a_message_takes_leave_and_unpins_a_pinned_one() {
    let mut app = connected();
    let mut pinned = message("e:$pinned", false);
    pinned.can_pin = true;
    pinned.pinned = true;
    let mut pinnable = message("e:$pinnable", false);
    pinnable.can_pin = true;
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("e:$bob", false), pinnable, pinned]),
    }));
    assert!(app.dispatch(Action::PinMessage("e:$bob".into())).is_empty());
    assert!(matches!(
        app.dispatch(Action::PinMessage("e:$pinnable".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Pin { room, item, pinned: true }))]
            if room == "dm" && item == "e:$pinnable"
    ));
    assert!(matches!(
        app.dispatch(Action::PinMessage("e:$pinned".into()))
            .as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Pin {
            pinned: false,
            ..
        }))]
    ));
}

#[test]
fn suppressing_previews_keeps_the_messages_own_components() {
    let mut app = connected();
    let mut sample = message("d:10", true);
    sample.can_suppress_embeds = true;
    sample.cards = vec![
        Card::default(),
        Card {
            from_embed: true,
            ..Default::default()
        },
    ];
    let messages = timeline(vec![sample]);
    app.samples.insert("dm".into(), messages.clone());
    app.state.preview = true;
    app.state.messages = Arc::new(messages);

    app.dispatch(Action::SuppressEmbeds("d:10".into()));
    let updated = &app.state.messages[0];
    assert_eq!(updated.cards, [Card::default()]);
    assert!(!updated.can_suppress_embeds);
}

#[test]
fn suppressing_embeds_asks_the_backend_only_when_allowed() {
    let mut app = connected();
    let mut allowed = message("d:10", true);
    allowed.can_suppress_embeds = true;
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("d:9", false), allowed]),
    }));
    assert!(
        app.dispatch(Action::SuppressEmbeds("d:9".into()))
            .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::SuppressEmbeds("d:10".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::SuppressEmbeds { room, item }))]
            if room == "dm" && item == "d:10"
    ));
}

#[test]
fn only_an_answer_only_this_account_sees_is_dismissed() {
    let mut app = connected();
    let mut ephemeral = message("d:5", false);
    ephemeral.flags = 1 << 6;
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![message("d:4", false), ephemeral]),
    }));
    assert!(
        app.dispatch(Action::Overlay(OverlayAction::DismissEphemeral(
            "d:4".into()
        )))
        .is_empty()
    );
    assert!(matches!(
        app.dispatch(Action::Overlay(OverlayAction::DismissEphemeral("d:5".into()))).as_slice(),
        [Effect::Backend(Command::Apps(AppsCommand::DismissEphemeral { room, item }))]
            if room == "dm" && item == "d:5"
    ));
}

#[test]
fn deletion_needs_confirmation_and_queue_actions_need_a_pending_message() {
    let mut app = connected();
    let mut pending = message("t:txn", true);
    pending.delivery = Delivery::Failed;
    app.apply(Event::Room(RoomEvent::Timeline {
        room: "dm".into(),
        messages: timeline(vec![
            message("e:$bob", false),
            message("e:$mine", true),
            message("e:$other", true),
            pending,
        ]),
    }));
    app.dispatch(Action::RequestDelete("e:$bob".into()));
    assert!(app.state.confirm_delete.is_none());
    app.dispatch(Action::RequestDelete("e:$mine".into()));
    app.dispatch(Action::CancelDelete);
    assert!(app.dispatch(Action::ConfirmDelete).is_empty());
    app.dispatch(Action::RequestDelete("e:$mine".into()));
    assert!(matches!(
        app.dispatch(Action::ConfirmDelete).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Delete { item, .. }))] if item == "e:$mine"
    ));
    // Shift's quick Delete doesn't ask, and leaves another message's
    // question alone.
    app.dispatch(Action::RequestDelete("e:$mine".into()));
    assert!(app.dispatch(Action::DeleteNow("e:$bob".into())).is_empty());
    assert_eq!(app.state.confirm_delete.as_deref(), Some("e:$mine"));
    assert!(matches!(
        app.dispatch(Action::DeleteNow("e:$other".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Delete { item, .. }))] if item == "e:$other"
    ));
    assert_eq!(app.state.confirm_delete.as_deref(), Some("e:$mine"));
    // A quick Delete of the message being asked about ends the question.
    assert!(matches!(
        app.dispatch(Action::DeleteNow("e:$mine".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Delete { item, .. }))] if item == "e:$mine"
    ));
    assert!(app.state.confirm_delete.is_none());
    assert!(app.dispatch(Action::Retry("e:$mine".into())).is_empty());
    assert!(matches!(
        app.dispatch(Action::Retry("t:txn".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Retry { .. }))]
    ));
    assert!(matches!(
        app.dispatch(Action::CancelSend("t:txn".into())).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::Cancel { .. }))]
    ));
    assert!(matches!(
        app.dispatch(Action::React { item: "e:$bob".into(), key: "👍".into() }).as_slice(),
        [Effect::Backend(Command::Room(RoomCommand::React { key, .. }))] if key == "👍"
    ));
    app.state.primary_mut().trusted = false;
    assert!(
        app.dispatch(Action::React {
            item: "e:$bob".into(),
            key: "👍".into()
        })
        .is_empty()
    );
    assert!(!app.state.can_attach());
}
