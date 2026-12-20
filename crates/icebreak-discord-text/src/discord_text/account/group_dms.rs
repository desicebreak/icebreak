use super::*;

pub(super) fn group_dms(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::People(PeopleCommand::AddToGroup { room, users }) = command {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                let _ = events.send(Event::People(PeopleEvent::GroupChanged(Err(why.into()))));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let channel = room
                .as_deref()
                .and_then(discord::parse_room)
                .map(|(_, channel)| channel.to_owned());
            let result = match (&room, channel) {
                (Some(room), Some(channel)) => discord
                    .add_to_group(&channel, &users)
                    .await
                    .map(|()| room.clone()),
                (Some(_), None) => Err(anyhow::anyhow!(NOT_DISCORD)),
                (None, _) => discord.create_group(&users).await.map(|channel| {
                    discord::room_id(icebreak_discord_proto::ready::PRIVATE, &channel)
                }),
            };
            let result = result.map_err(|error| {
                tracing::warn!(error = format!("{error:#}"), "could not add to a group DM");
                if room.is_some() {
                    format!("Could not add them: {error}")
                } else {
                    format!("Could not make the group: {error}")
                }
            });
            let _ = events.send(Event::People(PeopleEvent::GroupChanged(result)));
        });
        return None;
    }
    if let Command::People(PeopleCommand::ReadGroupIcon(path)) = command {
        let events = events.clone();
        tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                super::own_profile::read_shaped(&path, (512, 512), (128, 128), "a group icon")
            })
            .await
            .map_err(|_| "Could not read the group icon.".to_owned())
            .and_then(|res| res);
            let _ = events.send(Event::People(PeopleEvent::GroupIconRead(result)));
        });
        return None;
    }
    if let Command::People(PeopleCommand::EditGroupDm { room, name, icon }) = command {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                let _ = events.send(Event::People(PeopleEvent::GroupEdited(Err(why.into()))));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let channel = discord::parse_room(&room).map(|(_, channel)| channel.to_owned());
            let result = match channel {
                Some(channel) => {
                    let encoded = icon.map(|picked| {
                        super::own_profile::picture(&picked)
                            .as_str()
                            .map(str::to_owned)
                    });
                    discord
                        .edit_group_dm(
                            &channel,
                            name.as_deref(),
                            encoded.as_ref().map(|opt| opt.as_deref()),
                        )
                        .await
                        .map_err(|error| {
                            tracing::warn!(error = format!("{error:#}"), "could not edit group DM");
                            format!("Could not update the group: {error}")
                        })
                }
                None => Err(NOT_DISCORD.to_owned()),
            };
            let _ = events.send(Event::People(PeopleEvent::GroupEdited(result)));
        });
        return None;
    }
    if let Command::Server(ServerCommand::DiscoverServers {
        category,
        query,
        offset,
    }) = command
    {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                let _ = events.send(Event::Server(ServerEvent::DiscoverLoaded {
                    category,
                    query,
                    offset,
                    result: Err(why.into()),
                }));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let result = discord
                .discover_servers(category, &query, 24, offset)
                .await
                .map(|page| icebreak_model::chat::DiscoveryPage {
                    total: page.total,
                    guilds: page
                        .guilds
                        .into_iter()
                        .map(|guild| icebreak_model::chat::DiscoverableServer {
                            id: guild.id,
                            name: guild.name,
                            description: guild.description,
                            icon: guild.icon,
                            splash: guild.splash,
                            members: guild.members,
                            online: guild.online,
                            vanity_url: guild.vanity_url,
                            verified: guild.verified,
                            partnered: guild.partnered,
                        })
                        .collect(),
                })
                .map_err(|error| {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not load server discovery"
                    );
                    format!("Could not load discoverable servers: {error}")
                });
            let _ = events.send(Event::Server(ServerEvent::DiscoverLoaded {
                category,
                query,
                offset,
                result,
            }));
        });
        return None;
    }
    if let Command::Server(ServerCommand::ReadServerCreateIcon(path)) = command {
        let events = events.clone();
        tokio::spawn(async move {
            let result = tokio::task::spawn_blocking(move || {
                super::own_profile::read_shaped(&path, (512, 512), (128, 128), "a server icon")
            })
            .await
            .map_err(|_| "Could not read the server icon.".to_owned())
            .and_then(|res| res);
            let _ = events.send(Event::Server(ServerEvent::ServerCreateIconRead(result)));
        });
        return None;
    }
    if let Command::Server(ServerCommand::CreateServer { name, icon }) = command {
        let discord = match discord {
            Ok(discord) => discord.clone(),
            Err(why) => {
                let _ = events.send(Event::Server(ServerEvent::ServerCreated(Err(why.into()))));
                return None;
            }
        };
        let events = events.clone();
        tokio::spawn(async move {
            let encoded = icon.and_then(|picked| {
                super::own_profile::picture(&Some(picked))
                    .as_str()
                    .map(str::to_owned)
            });
            let result = discord
                .create_server(&name, encoded.as_deref())
                .await
                .map_err(|error| {
                    tracing::warn!(error = format!("{error:#}"), "could not create server");
                    format!("Could not create the server: {error}")
                });
            let _ = events.send(Event::Server(ServerEvent::ServerCreated(result)));
        });
        return None;
    }
    Some(command)
}
