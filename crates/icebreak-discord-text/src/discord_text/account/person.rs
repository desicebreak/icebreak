use super::*;

/// Carries out a choice from a DM's menu: a change to a relationship, a note
/// or a nickname, or to the DM itself. Each says how it went.
pub(super) fn change_person(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) {
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            let _ = events.send(match command {
                Command::People(PeopleCommand::Note { user }) => Event::People(PeopleEvent::Note {
                    user,
                    result: Err(why.into()),
                }),
                Command::People(PeopleCommand::SetNote { .. })
                | Command::People(PeopleCommand::SetNickname { .. }) => {
                    Event::People(PeopleEvent::PersonSaved(Err(why.into())))
                }
                Command::People(PeopleCommand::Member { change, .. }) if from_dialog(&change) => {
                    Event::People(PeopleEvent::PersonSaved(Err(why.into())))
                }
                _ => Event::Error(why.into()),
            });
            return;
        }
    };
    let events = events.clone();
    let channel = |room: &str| {
        discord::parse_room(room)
            .map(|(_, channel)| channel.to_owned())
            .unwrap_or_default()
    };
    tokio::spawn(async move {
        let (result, what) = match command {
            Command::People(PeopleCommand::Note { user }) => {
                let result = discord.note(&user).await.map_err(|error| error.to_string());
                let _ = events.send(Event::People(PeopleEvent::Note { user, result }));
                return;
            }
            Command::People(PeopleCommand::SetNote { user, note }) => {
                let result = discord.set_note(&user, &note).await;
                let _ = events.send(Event::People(PeopleEvent::PersonSaved(
                    result.map_err(|error| error.to_string()),
                )));
                return;
            }
            Command::People(PeopleCommand::SetNickname { user, nickname }) => {
                let result = discord.set_friend_nickname(&user, &nickname).await;
                let _ = events.send(Event::People(PeopleEvent::PersonSaved(
                    result.map_err(|error| error.to_string()),
                )));
                return;
            }
            Command::People(PeopleCommand::Member {
                server,
                user,
                change,
            }) => {
                let guild = discord::parse_server(&server).unwrap_or_default();
                let dialog = from_dialog(&change);
                let (result, what) = match change {
                    MemberChange::Nickname(nick) => (
                        discord
                            .stepping_up(|| discord.set_member_nick(guild, &user, &nick))
                            .await,
                        "change the nickname",
                    ),
                    MemberChange::Role { role, add } => (
                        discord
                            .stepping_up(|| discord.member_role(guild, &user, &role, add))
                            .await,
                        if add {
                            "give the role"
                        } else {
                            "take the role away"
                        },
                    ),
                    MemberChange::Timeout { until_ms, reason } => (
                        discord
                            .stepping_up(|| discord.time_out(guild, &user, until_ms, &reason))
                            .await,
                        if until_ms.is_some() {
                            "time them out"
                        } else {
                            "remove the timeout"
                        },
                    ),
                    MemberChange::Kick { reason } => (
                        discord
                            .stepping_up(|| discord.kick(guild, &user, &reason))
                            .await,
                        "kick them",
                    ),
                    MemberChange::Ban {
                        delete_seconds,
                        reason,
                    } => (
                        discord
                            .stepping_up(|| discord.ban(guild, &user, delete_seconds, &reason))
                            .await,
                        "ban them",
                    ),
                    MemberChange::ServerMute(mute) => (
                        discord
                            .stepping_up(|| discord.server_mute(guild, &user, mute))
                            .await,
                        if mute {
                            "server mute them"
                        } else {
                            "unmute them"
                        },
                    ),
                    MemberChange::ServerDeafen(deaf) => (
                        discord
                            .stepping_up(|| discord.server_deafen(guild, &user, deaf))
                            .await,
                        if deaf {
                            "server deafen them"
                        } else {
                            "undeafen them"
                        },
                    ),
                    MemberChange::Move(to) => {
                        let channel = to
                            .as_deref()
                            .and_then(discord::parse_room)
                            .map(|(_, channel)| channel);
                        (
                            discord
                                .stepping_up(|| discord.move_member(guild, &user, channel))
                                .await,
                            if to.is_some() {
                                "move them"
                            } else {
                                "disconnect them"
                            },
                        )
                    }
                };
                if !dialog {
                    (result, what)
                } else {
                    if let Err(error) = &result {
                        tracing::warn!(error = format!("{error:#}"), "could not {what}");
                    }
                    let result = result.map_err(|error| format!("Could not {what}: {error}"));
                    let _ = events.send(Event::People(PeopleEvent::PersonSaved(result)));
                    return;
                }
            }
            Command::People(PeopleCommand::Relationship {
                user,
                change,
                location,
            }) => match change {
                RelationshipChange::Unfriend => {
                    (discord.unfriend(&user, location).await, "remove the friend")
                }
                RelationshipChange::Block => {
                    (discord.block(&user, true, location).await, "block them")
                }
                RelationshipChange::Unblock => {
                    (discord.block(&user, false, location).await, "unblock them")
                }
                RelationshipChange::Ignore => (discord.ignore(&user, true).await, "ignore them"),
                RelationshipChange::Unignore => {
                    (discord.ignore(&user, false).await, "stop ignoring them")
                }
            },
            Command::People(PeopleCommand::CloseDm { room }) => {
                (discord.close_dm(&channel(&room)).await, "close the DM")
            }
            Command::Room(RoomCommand::Notifications { place, change }) => {
                let (guild, channel) = match discord::parse_room(&place) {
                    Some((guild, channel)) => (guild, Some(channel)),
                    None => (discord::parse_server(&place).unwrap_or_default(), None),
                };
                let result = discord
                    .change_notifications(guild, channel, notification_change(change))
                    .await;
                (result, "change the notification settings")
            }
            Command::Room(RoomCommand::ThreadNotifications { room, change }) => {
                let result = match discord::parse_room(&room) {
                    Some((_, channel)) => {
                        discord
                            .change_thread_notifications(channel, notification_change(change))
                            .await
                    }
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                (result, "change the thread's notification settings")
            }
            Command::Server(ServerCommand::FolderNotifications { servers, change }) => {
                let guilds: Vec<&str> = servers
                    .iter()
                    .filter_map(|server| discord::parse_server(server))
                    .collect();
                let result = discord
                    .change_servers_notifications(&guilds, notification_change(change))
                    .await;
                (result, "change the folder's notification settings")
            }
            Command::Room(RoomCommand::PinChannel { room, flags }) => {
                let result = match discord::parse_room(&room) {
                    Some((guild, channel)) => discord.channel_flags(guild, channel, flags).await,
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                let pinned = flags & icebreak_discord_proto::notifications::PINNED != 0;
                (
                    result,
                    if pinned {
                        "pin the channel"
                    } else {
                        "unpin the channel"
                    },
                )
            }
            Command::Server(ServerCommand::MoveChannels {
                server,
                placements,
                lock,
            }) => {
                let id = |room: &str| {
                    discord::parse_room(room).map_or_else(String::new, |(_, id)| id.to_owned())
                };
                let placements: Vec<_> = placements
                    .iter()
                    .map(|placement| icebreak_discord_proto::ready::Placement {
                        id: id(&placement.room),
                        position: placement.position,
                        parent: placement
                            .parent
                            .as_ref()
                            .map(|parent| parent.as_deref().map(id)),
                    })
                    .collect();
                let lock = lock.as_deref().map(id);
                let result = match discord::parse_server(&server) {
                    Some(guild) => {
                        discord
                            .stepping_up(|| {
                                discord.move_channels(guild, placements.clone(), lock.as_deref())
                            })
                            .await
                    }
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                (result, "move the channel")
            }
            Command::Room(RoomCommand::FollowChannel { room, flags }) => {
                let result = match discord::parse_room(&room) {
                    Some((guild, channel)) => discord.channel_flags(guild, channel, flags).await,
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                let followed = icebreak_discord_proto::notifications::Override {
                    flags,
                    ..Default::default()
                }
                .followed();
                (
                    result,
                    if followed {
                        "add it to the channel list"
                    } else {
                        "remove it from the channel list"
                    },
                )
            }
            Command::Server(ServerCommand::ShowAllChannels {
                server,
                flags,
                follow,
            }) => {
                let result = match discord::parse_server(&server) {
                    Some(guild) => discord.show_all_channels(guild, flags, &follow).await,
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                (result, "change which channels show")
            }
            Command::Room(RoomCommand::JoinThread {
                room,
                join,
                location,
            }) => (
                discord.join_thread(&channel(&room), join, location).await,
                if join {
                    "join the thread"
                } else {
                    "leave the thread"
                },
            ),
            Command::Room(RoomCommand::Mute { room, muting }) => {
                let (muted, seconds) = mute(muting);
                let result = discord.mute_private(&channel(&room), muted, seconds).await;
                (
                    result,
                    if muted {
                        "mute the DM"
                    } else {
                        "unmute the DM"
                    },
                )
            }
            _ => return,
        };
        if let Err(error) = result {
            tracing::warn!(error = format!("{error:#}"), "could not {what}");
            let _ = events.send(Event::Error(format!("Could not {what}: {error}")));
        }
    });
}
