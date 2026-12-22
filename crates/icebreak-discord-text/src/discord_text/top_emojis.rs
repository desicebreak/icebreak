//! The emoji picker's "Top Emojis": the emoji a server uses most.

use super::*;

/// Asks for a server's most used emoji, or gives back any other command.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Expressions(ExpressionCommand::TopEmojis { server }) = command else {
        return Some(command);
    };
    let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
        let result = Err(discord.err().unwrap_or(commands::NOT_DISCORD).to_owned());
        let _ = events.send(Event::Expressions(ExpressionEvent::TopEmojis {
            server,
            result,
        }));
        return None;
    };
    let (discord, guild, events) = (discord.clone(), guild.to_owned(), events.clone());
    tokio::spawn(async move {
        let result = discord.top_emojis(&guild).await.map_err(|error| {
            tracing::info!(
                error = format!("{error:#}"),
                "couldn't load a server's top emoji"
            );
            error.to_string()
        });
        let _ = events.send(Event::Expressions(ExpressionEvent::TopEmojis {
            server,
            result,
        }));
    });
    None
}
