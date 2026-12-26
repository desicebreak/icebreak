//! The sticker picker's commands: Discord's default packs, and a sticker
//! clicked. Its pictures load as emoji and icons do.

use super::*;
use icebreak_model::chat::{Sticker, StickerCollection};

/// Carries out a sticker picker command, or gives back any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Expressions(command) = command else {
        return Some(command);
    };
    let discord = match (&command, discord) {
        (ExpressionCommand::StickerPacks | ExpressionCommand::SendSticker { .. }, Ok(discord)) => {
            discord.clone()
        }
        (ExpressionCommand::StickerPacks, Err(why)) => {
            let _ = events.send(Event::Expressions(ExpressionEvent::StickerPacks(Err(
                why.into()
            ))));
            return None;
        }
        (ExpressionCommand::SendSticker { room, .. }, Err(why)) => {
            let _ = events.send(Event::Expressions(ExpressionEvent::StickerSent {
                room: room.clone(),
                result: Err(why.into()),
            }));
            return None;
        }
        _ => return Some(Command::Expressions(command)),
    };
    let events = events.clone();
    match command {
        ExpressionCommand::StickerPacks => {
            tokio::spawn(async move {
                // What Icebreak kept shows at once, whether or not it is a
                // day old: Discord is asked only once it is.
                let mut ask = true;
                if let Some(kept) = discord.kept_sticker_packs().await {
                    ask = !icebreak_discord_api::cache::sticker_packs_are_fresh(kept.fetched);
                    let _ = events.send(Event::Expressions(ExpressionEvent::KeptStickerPacks(
                        kept.packs.into_iter().map(collection).collect(),
                    )));
                }
                if !ask {
                    return;
                }
                let result = discord
                    .sticker_packs()
                    .await
                    .map(|packs| packs.into_iter().map(collection).collect())
                    .map_err(|error| format!("Couldn't load the stickers: {error}"));
                let _ = events.send(Event::Expressions(ExpressionEvent::StickerPacks(result)));
            });
        }
        ExpressionCommand::SendSticker {
            room,
            id,
            reply,
            quiet_reply,
        } => {
            tokio::spawn(async move {
                let reply = match reply.as_deref().map(super::render::sent_id) {
                    Some(None) => Err("You can reply once that message has been sent.".to_owned()),
                    Some(Some(id)) => Ok(Some(id)),
                    None => Ok(None),
                };
                let result = match (discord::parse_room(&room), reply) {
                    (_, Err(why)) => Err(why),
                    (Some((guild, channel)), Ok(reply)) => discord
                        .send_sticker(guild, channel, &id, reply, !quiet_reply)
                        .await
                        .map_err(|error| format!("Couldn't send the sticker: {error}")),
                    (None, _) => Err("Stickers aren't on Matrix.".into()),
                };
                let _ = events.send(Event::Expressions(ExpressionEvent::StickerSent {
                    room,
                    result,
                }));
            });
        }
        _ => {}
    }
    None
}

/// A sticker as the picker sends and names it.
fn sticker(sticker: icebreak_discord_proto::stickers::Sticker) -> Sticker {
    Sticker {
        picture: sticker.picture(),
        id: sticker.id,
        name: sticker.name,
        format: sticker.format,
        usable: true,
        tags: sticker.tags,
    }
}

/// A pack as the picker lists it.
fn collection(collection: icebreak_discord_proto::stickers::Collection) -> StickerCollection {
    StickerCollection {
        id: collection.id,
        name: collection.name,
        stickers: collection.stickers.into_iter().map(sticker).collect(),
        cover: collection.cover,
    }
}
