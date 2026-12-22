//! For Later: the saved messages listed once, kept by the gateway's word of
//! them, and a due reminder's notification.

use super::*;
use icebreak_app_state::SavedAction;
use icebreak_model::chat::{AccountPresence, SavedMessage};
use icebreak_protocol::chat::{SavedCommand, SavedEvent};

fn saved(item: &str, saved_ms: u64, due_ms: Option<u64>) -> SavedMessage {
    SavedMessage {
        room: "discord:10:11".into(),
        item: item.into(),
        saved_ms,
        due_ms,
        message: None,
    }
}

/// The application with a Discord account linked.
fn linked() -> Application {
    let mut app = connected();
    app.state.discord_mut().linked = true;
    app
}

fn came(app: &mut Application, event: SavedEvent) {
    app.apply(Event::Room(RoomEvent::Saved(event)));
}

fn listed(app: &Application) -> Vec<&str> {
    app.state
        .saved
        .list
        .iter()
        .map(|saved| saved.item.as_str())
        .collect()
}

fn asked(effects: &[Effect]) -> &SavedCommand {
    match effects {
        [Effect::Backend(Command::Room(RoomCommand::Saved(command)))] => command,
        _ => panic!("no saved command"),
    }
}

#[test]
fn saved_messages_are_listed_once_and_follow_what_changes() {
    let mut app = linked();
    let load = |app: &mut Application| app.dispatch(Action::Saved(SavedAction::Load));
    assert!(matches!(asked(&load(&mut app)), SavedCommand::List));
    assert!(load(&mut app).is_empty(), "one is on its way");

    came(
        &mut app,
        SavedEvent::Listed(Ok(vec![saved("d:1", 1, None), saved("d:2", 2, None)])),
    );
    assert_eq!(listed(&app), ["d:2", "d:1"], "newest saved first");
    assert!(load(&mut app).is_empty(), "listed already");

    came(
        &mut app,
        SavedEvent::Changed(Box::new(saved("d:3", 3, Some(9)))),
    );
    came(
        &mut app,
        SavedEvent::Changed(Box::new(saved("d:1", 1, Some(9)))),
    );
    assert_eq!(listed(&app), ["d:3", "d:2", "d:1"]);
    assert_eq!(app.state.saved.find("d:1").unwrap().due_ms, Some(9));

    let effects = app.dispatch(Action::Saved(SavedAction::Unremind("d:1".into())));
    assert!(matches!(
        asked(&effects),
        SavedCommand::Save { item, due_ms: None, .. } if item == "d:1"
    ));
    let effects = app.dispatch(Action::Saved(SavedAction::Unsave("d:2".into())));
    assert!(matches!(
        asked(&effects),
        SavedCommand::Unsave { room, item } if room == "discord:10:11" && item == "d:2"
    ));
    came(&mut app, SavedEvent::Removed { item: "d:2".into() });
    assert_eq!(listed(&app), ["d:3", "d:1"]);

    // A new session may have missed changes: they are asked for again,
    // while those known stay.
    let effects = app.apply(Event::Room(RoomEvent::Saved(SavedEvent::Stale)));
    assert!(matches!(asked(&effects), SavedCommand::List));
    assert_eq!(listed(&app), ["d:3", "d:1"]);

    // One that failed is asked for again when next needed.
    came(&mut app, SavedEvent::Listed(Err("offline".into())));
    assert!(matches!(asked(&load(&mut app)), SavedCommand::List));
}

#[test]
fn a_due_reminder_notifies_unless_in_do_not_disturb() {
    let mut app = linked();
    came(
        &mut app,
        SavedEvent::Listed(Ok(vec![saved("d:1", 1, Some(1)), saved("d:2", 2, None)])),
    );
    let remind = |app: &mut Application, item: &str| {
        app.dispatch(Action::Saved(SavedAction::Remind(item.into())))
    };
    assert!(matches!(
        remind(&mut app, "d:1").as_slice(),
        [Effect::Notify(alert)]
            if alert.room == "discord:10:11"
                && alert.body == "Reminder for a message that was deleted"
    ));
    assert!(remind(&mut app, "d:2").is_empty(), "a bookmark");

    app.state.discord_mut().presence = Some(AccountPresence::DoNotDisturb);
    assert!(remind(&mut app, "d:1").is_empty());
}
