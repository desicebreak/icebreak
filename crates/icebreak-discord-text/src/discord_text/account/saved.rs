//! Discord's For Later: listing, saving and forgetting the saved messages,
//! and the gateway's word of them.

use std::sync::Arc;

use icebreak_discord_proto::{ready::PRIVATE, saved::Saved};
use icebreak_model::{chat::SavedMessage, ids};
use icebreak_protocol::chat::{SavedCommand, SavedEvent};

use super::*;

/// Carries out a command about the saved messages, or gives back any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Room(RoomCommand::Saved(command)) = command else {
        return Some(command);
    };
    let events = events.clone();
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            match command {
                SavedCommand::List => tell(&events, SavedEvent::Listed(Err(why.into()))),
                SavedCommand::Save { room, .. } | SavedCommand::Unsave { room, .. } => {
                    refused(&events, room, why.into());
                }
            }
            return None;
        }
    };
    tokio::spawn(async move {
        match command {
            SavedCommand::List => {
                let result = match discord.saved_messages().await {
                    Ok(found) => Ok(found.iter().map(|saved| shown(&discord, saved)).collect()),
                    Err(error) => {
                        let error = format!("{error:#}");
                        tracing::warn!(error, "could not list saved messages");
                        Err(error)
                    }
                };
                tell(&events, SavedEvent::Listed(result));
            }
            SavedCommand::Save { room, item, due_ms } => {
                let Some((channel, message)) = place(&room, &item) else {
                    return;
                };
                match discord.save_message(&channel, &message, due_ms).await {
                    Ok(saved) => {
                        let saved = Box::new(shown(&discord, &saved));
                        tell(&events, SavedEvent::Changed(saved));
                    }
                    Err(error) => {
                        let why = format!("Couldn't save the message: {error}");
                        refused(&events, room, why);
                    }
                }
            }
            SavedCommand::Unsave { room, item } => {
                let Some((channel, message)) = place(&room, &item) else {
                    return;
                };
                match discord.unsave_message(&channel, &message).await {
                    Ok(()) => tell(&events, SavedEvent::Removed { item }),
                    Err(error) => refused(
                        &events,
                        room,
                        format!("Couldn't remove the saved message: {error}"),
                    ),
                }
            }
        }
    });
    None
}

/// Takes the live events that tell of saved messages; true for one of them.
pub(in super::super) fn live(
    event: &Result<Live, RecvError>,
    discord: &Discord,
    events: &UnboundedSender<Event>,
) -> bool {
    match event {
        Ok(Live::SavedMessage(saved)) => {
            let saved = Box::new(shown(discord, saved));
            tell(events, SavedEvent::Changed(saved));
        }
        Ok(Live::SavedMessageDeleted { message }) => tell(
            events,
            SavedEvent::Removed {
                item: format!("d:{message}"),
            },
        ),
        Ok(Live::SavedMessagesStale) => tell(events, SavedEvent::Stale),
        // Events were missed, maybe some of these.
        Err(_) => {
            tell(events, SavedEvent::Stale);
            return false;
        }
        Ok(_) => return false,
    }
    true
}

fn tell(events: &UnboundedSender<Event>, event: SavedEvent) {
    let _ = events.send(Event::Room(RoomEvent::Saved(event)));
}

fn refused(events: &UnboundedSender<Event>, room: String, message: String) {
    let _ = events.send(Event::Room(RoomEvent::RoomError { room, message }));
}

/// The channel and message ids of the message `item` of `room`.
fn place(room: &str, item: &str) -> Option<(String, String)> {
    let (_, channel) = discord::parse_room(room)?;
    Some((channel.to_owned(), ids::item_order(item)?.to_string()))
}

/// A saved message as For Later shows it: its message as a search would, in
/// its room.
fn shown(discord: &Discord, saved: &Saved) -> SavedMessage {
    // The message object names no server; its save data does.
    let message = saved.message.clone().map(|mut message| {
        message.guild_id = message.guild_id.or_else(|| saved.guild_id.clone());
        message
    });
    let found = message
        .as_ref()
        .map(|message| mentioned(discord, std::slice::from_ref(message)));
    let (room, message) = match found.and_then(|mut found| found.pop()) {
        Some((room, message)) => (room, Some(Arc::new(message))),
        None => {
            let guild = saved.guild_id.as_deref().unwrap_or(PRIVATE);
            (discord::room_id(guild, &saved.channel_id), None)
        }
    };
    SavedMessage {
        room,
        item: format!("d:{}", saved.message_id),
        saved_ms: saved.saved_ms,
        due_ms: saved.due_ms,
        message,
    }
}
