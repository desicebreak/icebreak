use super::*;

pub(super) fn voice_invites(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::Media(MediaCommand::StartVoiceRecording { room, device }) = command {
        if let Err(error) =
            icebreak_discord_voice::voice_recorder::start(room, device, events.clone())
        {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not start voice recording"
            );
            let _ = events.send(Event::Media(MediaEvent::VoiceRecordingEnded(Err(format!(
                "Could not start recording: {error}"
            )))));
        }
        return None;
    }
    if let Command::Media(MediaCommand::CancelVoiceRecording) = command {
        tokio::task::spawn_blocking(icebreak_discord_voice::voice_recorder::cancel);
        return None;
    }
    if let Command::Media(MediaCommand::SendVoiceRecording {
        room,
        reply_to,
        reply_ping,
    }) = command
    {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                tokio::task::spawn_blocking(icebreak_discord_voice::voice_recorder::cancel);
                let _ = events.send(Event::Media(MediaEvent::VoiceRecordingEnded(Err(
                    why.into()
                ))));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let parsed = discord::parse_room(&room)
                .map(|(guild, channel)| (guild.to_owned(), channel.to_owned()));
            let room_for_finish = room.clone();
            let recorded = tokio::task::spawn_blocking(move || {
                icebreak_discord_voice::voice_recorder::finish(&room_for_finish)
            })
            .await
            .map_err(|_| "Voice recording failed.".to_owned())
            .and_then(|res| res.map_err(|error| format!("Could not finish recording: {error}")));
            let result = match (parsed, recorded) {
                (Some((guild, channel)), Ok(recorded)) => {
                    let nonce = icebreak_discord_proto::message::nonce();
                    let reply_id = reply_to.as_deref().and_then(|item| item.strip_prefix("d:"));
                    let options = icebreak_discord_api::api::Sending {
                        nonce: &nonce,
                        reply: reply_id,
                        ping_reply: reply_ping,
                        silent: false,
                    };
                    discord
                        .send_voice_message(
                            &guild,
                            &channel,
                            recorded.ogg,
                            recorded.duration_secs,
                            &recorded.waveform,
                            options,
                        )
                        .await
                        .map(|_| ())
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not send voice message"
                            );
                            format!("Could not send voice message: {error}")
                        })
                }
                (None, _) => Err(NOT_DISCORD.to_owned()),
                (_, Err(error)) => Err(error),
            };
            let _ = events.send(Event::Media(MediaEvent::VoiceRecordingEnded(result)));
        });
        return None;
    }
    if let Command::People(PeopleCommand::RemoveFromGroup { room, user }) = command {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                let _ = events.send(Event::People(PeopleEvent::PersonSaved(Err(why.into()))));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let result = match discord::parse_room(&room) {
                Some((_, channel)) => {
                    discord
                        .remove_from_group(channel, &user)
                        .await
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not remove member from group DM"
                            );
                            format!("Could not remove them from the group: {error}")
                        })
                }
                None => Err(NOT_DISCORD.to_owned()),
            };
            let _ = events.send(Event::People(PeopleEvent::PersonSaved(result)));
        });
        return None;
    }
    if let Command::People(PeopleCommand::TransferGroupOwnership { room, user }) = command {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                let _ = events.send(Event::People(PeopleEvent::PersonSaved(Err(why.into()))));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let result = match discord::parse_room(&room) {
                Some((_, channel)) => discord
                    .transfer_group_ownership(channel, &user)
                    .await
                    .map_err(|error| {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not transfer group DM ownership"
                        );
                        format!("Could not transfer group ownership: {error}")
                    }),
                None => Err(NOT_DISCORD.to_owned()),
            };
            let _ = events.send(Event::People(PeopleEvent::PersonSaved(result)));
        });
        return None;
    }
    if let Command::Server(ServerCommand::CreateInvite {
        room,
        max_age,
        max_uses,
    }) = command
    {
        let channel = discord::parse_room(&room).map(|(_, channel)| channel.to_owned());
        match (discord, channel) {
            (Ok(discord), Some(channel)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .create_invite(&channel, max_age, max_uses)
                        .await
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not make an invite"
                            );
                            format!("Could not make an invite: {error}")
                        });
                    let _ = events.send(Event::Server(ServerEvent::InviteMade { room, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Server(ServerEvent::InviteMade {
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::SendInvite { user, room, link }) = command {
        let channel = discord::parse_room(&room).map(|(_, channel)| channel.to_owned());
        match (discord, channel) {
            (Ok(discord), Some(channel)) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let sent = match link {
                        Some(link) => discord.send_invite_link(&user, &link).await,
                        None => discord.send_invite(&user, &channel).await,
                    };
                    let result = sent.map_err(|error| {
                        tracing::warn!(error = format!("{error:#}"), "could not send an invite");
                        format!("Couldn't send the invite: {error}")
                    });
                    let _ = events.send(Event::Server(ServerEvent::InviteSent {
                        user,
                        room,
                        result,
                    }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Server(ServerEvent::InviteSent {
                    user,
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::ResolveInvite { code, typed }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .invite(&code, typed.as_deref())
                        .await
                        .map(|preview| invite_preview(&preview))
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not look up an invite"
                            );
                            error.to_string()
                        });
                    let _ =
                        events.send(Event::Server(ServerEvent::InviteResolved { code, result }));
                });
            }
            Err(error) => {
                let _ = events.send(Event::Server(ServerEvent::InviteResolved {
                    code,
                    result: Err(error.into()),
                }));
            }
        }
        return None;
    }
    Some(command)
}
