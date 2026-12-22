//! The emoji picker's "Top Emojis": asked of Discord once a server.

use super::super::slash_commands::in_discord_channel;
use super::*;

fn asks(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|effect| {
            matches!(effect,
                Effect::Backend(Command::Expressions(ExpressionCommand::TopEmojis { server }))
                    if server == SERVER)
        })
        .count()
}

#[test]
fn top_emojis_are_asked_once_a_server_and_forgotten_with_the_account() {
    let (mut app, room) = in_discord_channel();
    let ask = || Action::Picker(PickerAction::AskTopEmojis);
    // No room, no server to ask about.
    app.state.selected = None;
    assert_eq!(asks(&app.dispatch(ask())), 0);
    app.state.selected = Some(room);
    assert_eq!(asks(&app.dispatch(ask())), 1);
    assert_eq!(asks(&app.dispatch(ask())), 0, "asked already");
    let came = |result| {
        Event::Expressions(ExpressionEvent::TopEmojis {
            server: SERVER.into(),
            result,
        })
    };
    app.apply(came(Ok(vec!["31".into(), "30".into()])));
    assert_eq!(app.state.discord().top_emojis[SERVER], ["31", "30"]);
    assert_eq!(asks(&app.dispatch(ask())), 0);

    app.apply(Event::Account(Network::Discord, AccountEvent::Unlinked));
    assert!(app.state.discord().top_emojis.is_empty());
    // A late answer for the account gone leaves nothing behind.
    app.apply(came(Ok(vec!["31".into()])));
    assert!(app.state.discord().top_emojis.is_empty());
}
