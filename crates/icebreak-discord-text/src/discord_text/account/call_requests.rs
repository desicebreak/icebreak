use super::*;

pub(super) fn call_requests(
    command: Command,
    discord: Result<&Discord, &str>,
    previews: &SharedPreviews,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::Room(RoomCommand::CallRegions) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .voice_regions(None)
                        .await
                        .map_err(|error| error.to_string());
                    let _ = events.send(Event::Room(RoomEvent::CallRegions(
                        result.map(voice_regions),
                    )));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Room(RoomEvent::CallRegions(Err(why.into()))));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::SetCallRegion { room, region }) = command {
        if let (Ok(discord), Some((guild, channel))) = (discord, discord::parse_room(&room))
            && guild == icebreak_discord_proto::ready::PRIVATE
        {
            let (discord, events, channel) = (discord.clone(), events.clone(), channel.to_owned());
            tokio::spawn(async move {
                if let Err(error) = discord.set_call_region(&channel, &region).await {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room,
                        message: format!("Could not change the call region: {error}"),
                    }));
                }
            });
        }
        return None;
    }
    if let Command::Room(RoomCommand::DeclineCall { room }) = command {
        if let (Ok(discord), Some((_, channel))) = (discord, discord::parse_room(&room)) {
            let (discord, events, channel) = (discord.clone(), events.clone(), channel.to_owned());
            // The call stops ringing when Discord confirms it.
            tokio::spawn(async move {
                if let Err(error) = discord.decline(&channel).await {
                    let _ = events.send(Event::Room(RoomEvent::RoomError {
                        room,
                        message: format!("Could not decline the call: {error}"),
                    }));
                }
            });
        }
        return None;
    }
    if let Command::People(PeopleCommand::AnswerRequest { room, accept }) = command {
        match (discord, discord::parse_room(&room)) {
            (Ok(discord), Some((_, channel))) => {
                let (discord, events, channel) =
                    (discord.clone(), events.clone(), channel.to_owned());
                // The DM list changes when Discord confirms it.
                tokio::spawn(async move {
                    if let Err(error) = discord.answer_request(&channel, accept).await {
                        let _ = events.send(Event::Room(RoomEvent::RoomError {
                            room,
                            message: format!(
                                "Could not {} the message request: {error}",
                                if accept { "accept" } else { "ignore" }
                            ),
                        }));
                    }
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: discord.err().unwrap_or(NOT_DISCORD).into(),
                }));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::Pins { room }) = command {
        let place = discord::parse_room(&room)
            .map(|(guild, channel)| (guild.to_owned(), channel.to_owned()));
        match (discord, place) {
            (Ok(discord), Some((guild, channel))) => {
                let (discord, events) = (discord.clone(), events.clone());
                let previews = previews.clone();
                tokio::spawn(async move {
                    let pins = match discord.pins(&guild, &channel).await {
                        Ok(pins) => pins,
                        Err(error) => {
                            tracing::warn!(error = format!("{error:#}"), "could not list pins");
                            let result = Err(error.to_string());
                            let _ = events.send(Event::Room(RoomEvent::Pins { room, result }));
                            return;
                        }
                    };
                    // The list shows at once, its pictures as they come.
                    let mut found = found_in(&discord, &room, &pins);
                    let _ = events.send(Event::Room(RoomEvent::Pins {
                        room: room.clone(),
                        result: Ok(found.clone()),
                    }));
                    with_previews(&discord, &previews, &pins, &mut found).await;
                    let _ = events.send(Event::Room(RoomEvent::Pins {
                        room,
                        result: Ok(found),
                    }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::Pins {
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::RecentMentions(query)) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    // Only a Discord server's id names a server to ask of.
                    let guild = query.server.as_deref().and_then(discord::parse_server);
                    let asked = discord.recent_mentions(query.everyone, query.roles, guild);
                    let result = match asked.await {
                        Ok(messages) => Ok(mentioned(&discord, &messages)),
                        Err(error) => {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not list recent mentions"
                            );
                            Err(error.to_string())
                        }
                    };
                    let _ = events.send(Event::Room(RoomEvent::RecentMentions { query, result }));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Room(RoomEvent::RecentMentions {
                    query,
                    result: Err(why.into()),
                }));
            }
        }
        return None;
    }
    Some(command)
}
