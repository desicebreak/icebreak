//! The composer's apps launcher: writing the command chosen there.

use super::super::slash_commands::{command_index, in_discord_channel};
use super::*;

/// The apps launcher starts exactly the command chosen, and the message the
/// composer held comes back once the command is sent or closed.
#[test]
fn a_command_chosen_in_the_launcher_keeps_the_message_being_written() {
    let (mut app, room) = in_discord_channel();
    app.dispatch(Action::Overlay(OverlayAction::AskAppCommands));
    app.apply(Event::Apps(AppsEvent::CommandIndex {
        room,
        index: Ok(command_index()),
    }));
    let write = |app: &mut Application, command: &str, path: &[&str]| {
        app.dispatch(Action::Overlay(OverlayAction::WriteCommand {
            command: command.into(),
            path: path.iter().map(|part| (*part).to_owned()).collect(),
        }))
    };
    let saved = |effects: &[Effect]| {
        effects.iter().find_map(|effect| match effect {
            Effect::Backend(Command::Room(RoomCommand::SaveDraft { body, .. })) => {
                Some(body.clone())
            }
            _ => None,
        })
    };
    app.dispatch(Action::SetDraft("half a thought".into()));
    let effects = write(&mut app, "503", &["set"]);
    assert_eq!(
        app.state.command_draft().expect("written").name,
        "config set"
    );
    assert_eq!(app.state.draft(), "");
    // What's saved stays the message.
    assert_eq!(saved(&effects).as_deref(), Some("half a thought"));

    // Another command takes its place, and the message stays kept; so does
    // the same one chosen again.
    write(&mut app, "502", &[]);
    app.dispatch(Action::SetDraft("loud".into()));
    write(&mut app, "502", &[]);
    assert_eq!(app.state.draft(), "loud");
    app.dispatch(Action::Overlay(OverlayAction::CloseCommand(false)));
    assert!(app.state.command_draft().is_none());
    assert_eq!(app.state.draft(), "half a thought");

    // Sent, it gives the message back too.
    write(&mut app, "501", &[]);
    app.dispatch(Action::Send);
    assert_eq!(app.state.draft(), "half a thought");

    // Backspace puts the name back to pick another; erasing that brings the
    // message back.
    write(&mut app, "501", &[]);
    app.dispatch(Action::Overlay(OverlayAction::CloseCommand(true)));
    assert_eq!(app.state.draft(), "/ping");
    app.dispatch(Action::SetDraft(String::new()));
    assert_eq!(app.state.draft(), "half a thought");

    // A command the room doesn't offer starts nothing.
    write(&mut app, "601", &[]);
    assert!(app.state.command_draft().is_none());
    assert_eq!(app.state.draft(), "half a thought");
}
