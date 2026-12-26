use super::*;

pub(super) fn own_status(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::People(PeopleCommand::Profile {
        room,
        user,
        effect,
        frame,
        badges: wants_badge_levels,
    }) = command
    {
        match (discord, discord::parse_room(&room)) {
            (Ok(discord), Some((guild, _))) => {
                let (discord, events, guild) = (discord.clone(), events.clone(), guild.to_owned());
                tokio::spawn(async move {
                    // A frame the shop described already comes with the card.
                    let framed = |profile: icebreak_discord_proto::profile::Profile| {
                        let layers = profile
                            .frame
                            .as_deref()
                            .filter(|_| frame)
                            .and_then(|sku| discord.kept_frame(sku))
                            .flatten();
                        let mut shown = chat_profile(&discord, &guild, profile);
                        if let Some(layers) = layers {
                            shown.frame = layers.iter().map(Into::into).collect();
                        }
                        shown
                    };
                    let kept = |profile| {
                        let _ = events.send(Event::People(PeopleEvent::KeptProfile {
                            user: user.clone(),
                            profile: Box::new(framed(profile)),
                        }));
                    };
                    let profile = match discord.profile(&guild, &user, kept).await {
                        Ok(profile) => profile,
                        Err(error) => {
                            tracing::warn!(%error, "could not fetch a Discord profile");
                            let _ = events.send(Event::People(PeopleEvent::Profile {
                                user,
                                result: Err(error.to_string()),
                            }));
                            return;
                        }
                    };
                    // The effect over the card is the shop's to describe, and
                    // comes after the card does.
                    let effect = profile.effect.clone().filter(|_| effect);
                    // A frame not yet described comes after the card, as the
                    // effect does.
                    let frame_sku = profile
                        .frame
                        .clone()
                        .filter(|sku| frame && discord.kept_frame(sku).is_none());
                    let mut badges = profile.badges.clone();
                    let _ = events.send(Event::People(PeopleEvent::Profile {
                        user: user.clone(),
                        result: Ok(Box::new(framed(profile))),
                    }));
                    // The effect and the badges' levels come after the card is
                    // on screen, and together, as neither waits for the other.
                    let effect_events = events.clone();
                    let effect_discord = discord.clone();
                    let effect_task = async move {
                        let Some(sku) = effect else { return };
                        match effect_discord.profile_effect(&sku).await {
                            Ok(Some(effect)) => {
                                let _ = effect_events.send(Event::People(
                                    PeopleEvent::ProfileEffect(Arc::new((&*effect).into())),
                                ));
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!(%error, "could not fetch a Discord profile effect");
                            }
                        }
                    };
                    let badges_task = async {
                        if !wants_badge_levels {
                            return;
                        }
                        if discord.badge_levels(&guild, &user, &mut badges).await {
                            let _ = events.send(Event::People(PeopleEvent::BadgeLevels {
                                user: user.clone(),
                                badges: chat_badges(std::mem::take(&mut badges)),
                            }));
                        }
                    };
                    // The note this account keeps on them fills the full profile's.
                    let note_task = async {
                        if let Ok(note) = discord.note(&user).await {
                            let _ = events.send(Event::People(PeopleEvent::Note {
                                user: user.clone(),
                                result: Ok(note),
                            }));
                        }
                    };
                    let frame_task = async {
                        let Some(sku) = frame_sku else { return };
                        match discord.profile_frame(&sku).await {
                            Ok(Some(layers)) => {
                                let _ = events.send(Event::People(PeopleEvent::ProfileFrame {
                                    user: user.clone(),
                                    frame: layers.iter().map(Into::into).collect(),
                                }));
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!(%error, "could not fetch a Discord profile frame");
                            }
                        }
                    };
                    // Their presence there, which the member list knows only
                    // for the rows it has loaded, as Discord's client asks.
                    let presence_task = async {
                        if let Some(found) = discord.member_presence(&guild, &user).await {
                            let _ = events.send(Event::People(PeopleEvent::ProfilePresence {
                                user: user.clone(),
                                presence: discord::presence(found.presence),
                                activity: found.activity,
                                activities: found.activities,
                            }));
                        }
                    };
                    tokio::join!(
                        effect_task,
                        badges_task,
                        note_task,
                        frame_task,
                        presence_task
                    );
                });
            }
            (discord, _) => {
                let _ = events.send(Event::People(PeopleEvent::Profile {
                    user,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::People(PeopleCommand::Friend { user, add }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                // The lists change when Discord confirms it.
                tokio::spawn(async move {
                    let result = if add {
                        discord.befriend(&user).await
                    } else {
                        discord.remove_friend_request(&user).await
                    };
                    if let Err(error) = result {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not change a friend request"
                        );
                        let _ = events.send(Event::Error(format!(
                            "Could not {} the friend request: {error}",
                            if add { "send or accept" } else { "remove" }
                        )));
                    }
                });
            }
            Err(why) => {
                let _ = events.send(Event::Error(why.into()));
            }
        }
        return None;
    }
    if let Command::People(PeopleCommand::AddFriend { username }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .add_friend_by_username(&username)
                        .await
                        .map(|()| username)
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not send a friend request by username"
                            );
                            error.to_string()
                        });
                    let _ = events.send(Event::People(PeopleEvent::FriendAdded(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::People(PeopleEvent::FriendAdded(Err(why.into()))));
            }
        }
        return None;
    }
    if let Command::Expressions(ExpressionCommand::PlacesUsed) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .places_used()
                        .await
                        .map(places_used)
                        .map_err(|error| error.to_string());
                    let _ = events.send(Event::Expressions(ExpressionEvent::PlacesUsed(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Expressions(ExpressionEvent::PlacesUsed(Err(
                    why.into()
                ))));
            }
        }
        return None;
    }
    if let Command::Account(AccountCommand::SetCustomStatus(custom)) = command {
        match discord {
            Ok(discord) => {
                let events = events.clone();
                let custom = custom.map(|custom| icebreak_discord_proto::settings::CustomStatus {
                    text: custom.text,
                    emoji_name: custom.emoji,
                    emoji_id: custom.emoji_id,
                    expires_at_ms: custom.expires_at_ms,
                });
                // Made now, so changes keep the order they were asked in.
                let change = discord.set_custom_status(custom);
                tokio::spawn(async move {
                    let result = change.await.map_err(|error| {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not set the custom status"
                        );
                        error.to_string()
                    });
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::CustomStatusSet(result),
                    ));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::CustomStatusSet(Err(why.into())),
                ));
            }
        }
        return None;
    }
    if let Command::Account(AccountCommand::Inactive {
        since,
        show_idle,
        idle_after_ms,
    }) = command
    {
        if let Ok(discord) = discord {
            discord.set_inactive(since, show_idle, idle_after_ms);
        }
        return None;
    }
    if let Command::Expressions(ExpressionCommand::SoundboardVolume(volume)) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .set_soundboard_volume(volume)
                        .await
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not change the soundboard volume"
                            );
                            error.to_string()
                        });
                    let _ = events.send(Event::Expressions(ExpressionEvent::SoundboardVolumeSet(
                        result,
                    )));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Expressions(ExpressionEvent::SoundboardVolumeSet(
                    Err(why.into()),
                )));
            }
        }
        return None;
    }
    if let Command::Expressions(ExpressionCommand::SoundCatalog) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result =
                        match icebreak_discord_voice::soundboard::Catalog::load(&discord).await {
                            Ok(catalog) => Ok(catalog.groups(&discord.snapshots().borrow()).into()),
                            Err(error) => {
                                tracing::warn!(
                                    error = format!("{error:#}"),
                                    "could not list the soundboard's sounds"
                                );
                                Err(error.to_string())
                            }
                        };
                    let _ = events.send(Event::Expressions(ExpressionEvent::SoundCatalog(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Expressions(ExpressionEvent::SoundCatalog(Err(
                    why.into()
                ))));
            }
        }
        return None;
    }
    if let Command::Expressions(ExpressionCommand::SetJoinSound { server, sound }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let sound = sound
                        .as_ref()
                        .map(|(id, guild)| (id.as_str(), guild.as_deref()));
                    let result = discord
                        .set_join_sound(server.as_deref(), sound)
                        .await
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not change the join sound"
                            );
                            error.to_string()
                        });
                    let _ = events.send(Event::Expressions(ExpressionEvent::JoinSoundSet(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Expressions(ExpressionEvent::JoinSoundSet(Err(
                    why.into()
                ))));
            }
        }
        return None;
    }
    if let Command::Account(AccountCommand::ShowGame(shown)) = command {
        match discord {
            Ok(discord) => {
                let events = events.clone();
                let change = discord.set_show_game(shown);
                tokio::spawn(async move {
                    let result = change.await.map_err(|error| {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not change sharing the game played"
                        );
                        error.to_string()
                    });
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::ShowGameSet(result),
                    ));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::ShowGameSet(Err(why.into())),
                ));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::FileServer {
        server,
        source_folder,
        target,
        folder,
        before,
    }) = command
    {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .file_server(&server, source_folder, &target, folder, before)
                        .await
                        .map_err(|error| error.to_string());
                    let _ = events.send(Event::Server(ServerEvent::ServerFiled(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Server(ServerEvent::ServerFiled(Err(why.into()))));
            }
        }
        return None;
    }
    if let Command::Server(ServerCommand::EditFolder {
        folder,
        name,
        color,
    }) = command
    {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .edit_folder(&folder, name, color)
                        .await
                        .map_err(|error| error.to_string());
                    let _ = events.send(Event::Server(ServerEvent::ServerFiled(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Server(ServerEvent::ServerFiled(Err(why.into()))));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::FavoriteChannel { room, favorite }) = command {
        match discord {
            Ok(discord) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = match discord::parse_room(&room) {
                        Some((_, channel)) => discord
                            .favorite_channel(channel, favorite)
                            .await
                            .map_err(|error| error.to_string()),
                        None => Err("Invalid Discord channel".into()),
                    };
                    let _ = events.send(Event::Room(RoomEvent::ChannelFavorited(result)));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Room(RoomEvent::ChannelFavorited(Err(why.into()))));
            }
        }
        return None;
    }
    if let Command::Account(AccountCommand::SetStatus(status)) = command {
        match discord {
            Ok(discord) => {
                let events = events.clone();
                let change = discord.set_status(status.as_wire());
                tokio::spawn(async move {
                    let result = change.await.map_err(|error| {
                        tracing::warn!(error = format!("{error:#}"), "could not set the status");
                        error.to_string()
                    });
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::StatusSet(result),
                    ));
                });
            }
            Err(why) => {
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::StatusSet(Err(why.into())),
                ));
            }
        }
        return None;
    }
    Some(command)
}
