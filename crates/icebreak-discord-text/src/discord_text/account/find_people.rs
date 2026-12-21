use super::*;

pub(super) fn find_people(
    command: Command,
    discord: Result<&Discord, &str>,
    searches: &Arc<std::sync::atomic::AtomicU64>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    // Matrix looks for people too.
    if let Command::People(PeopleCommand::FindPeople { query }) = &command {
        if let Ok(discord) = discord {
            let people = discord
                .find_people(query)
                .into_iter()
                .map(|person| Contact {
                    detail: if person.friend {
                        "Discord friend".into()
                    } else {
                        "On Discord".into()
                    },
                    id: person.id,
                    name: person.name,
                    avatar: Some(person.avatar),
                    discord: true,
                })
                .collect();
            let _ = events.send(Event::People(PeopleEvent::People {
                query: query.clone(),
                discord: true,
                people,
            }));
        }
        return None;
    }
    if let Command::People(PeopleCommand::StartDm { id, discord: true }) = command {
        let discord = match discord {
            Ok(discord) => discord,
            Err(why) => {
                let _ = events.send(Event::People(PeopleEvent::DmStarted(Err(why.into()))));
                return None;
            }
        };
        let (discord, events) = (discord.clone(), events.clone());
        tokio::spawn(async move {
            let result = discord
                .open_dm(&id)
                .await
                .map(|channel| discord::room_id(icebreak_discord_proto::ready::PRIVATE, &channel))
                .map_err(|error| format!("Could not start the DM: {error}"));
            let _ = events.send(Event::People(PeopleEvent::DmStarted(result)));
        });
        return None;
    }
    if let Command::People(PeopleCommand::RoleMembers { room, role }) = command {
        if let (Ok(discord), Some((guild, _))) = (discord, discord::parse_room(&room)) {
            let snapshot = discord.snapshots().borrow().clone();
            let server = snapshot.servers.iter().find(|server| server.id == guild);
            let mut members: Vec<ChatMember> = discord
                .members_with_role(guild, &role)
                .into_iter()
                .map(|user| ChatMember {
                    bot: false,
                    name: discord.name(guild, &user).unwrap_or_else(|| user.clone()),
                    username: discord.username(&user),
                    avatar: Some(discord.avatar(Some(guild), &user)),
                    decoration: None,
                    nameplate: None,
                    style: None,
                    color: server.and_then(|server| discord.color(server, &user)),
                    role: Role::Member,
                    group: None,
                    presence: None,
                    activity: None,
                    activities: Default::default(),
                    roles: discord.roles(guild, &user),
                    timed_out_until: None,
                    tag: None,
                    boosting_since: None,
                    id: user,
                    group_icon: None,
                    role_icon: None,
                    color_end: None,
                })
                .collect();
            members.sort_by_key(|member| member.name.to_lowercase());
            let _ = events.send(Event::People(PeopleEvent::RoleMembers {
                name: server
                    .and_then(|server| server.role_names.get(&role))
                    .cloned()
                    .unwrap_or_else(|| "role".into()),
                color: server
                    .and_then(|server| server.role_colors.get(&role))
                    .map(|(_, color)| *color),
                room,
                role,
                members,
            }));
        }
        return None;
    }
    if let Command::People(PeopleCommand::SearchMembers { room, query }) = command {
        if let (Ok(discord), Some((guild, _))) = (discord, discord::parse_room(&room))
            && guild != icebreak_discord_proto::ready::PRIVATE
        {
            let (discord, events, guild) = (discord.clone(), events.clone(), guild.to_owned());
            let searches = searches.clone();
            let search = searches.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            tokio::spawn(async move {
                // Typing on asks for a longer name, which covers this one.
                tokio::time::sleep(SEARCH_PAUSE).await;
                if searches.load(std::sync::atomic::Ordering::Relaxed) != search {
                    return;
                }
                let found = match discord.search_members(&guild, &query).await {
                    Ok(found) => found,
                    Err(error) => {
                        tracing::debug!(%error, "could not search Discord members");
                        return;
                    }
                };
                let snapshot = discord.snapshots().borrow().clone();
                let server = snapshot.servers.iter().find(|server| server.id == guild);
                let members = found
                    .into_iter()
                    .map(|user| ChatMember {
                        bot: false,
                        name: discord.name(&guild, &user).unwrap_or_else(|| user.clone()),
                        username: discord.username(&user),
                        avatar: Some(discord.avatar(Some(&guild), &user)),
                        decoration: None,
                        nameplate: None,
                        style: None,
                        color: server.and_then(|server| discord.color(server, &user)),
                        role: Role::Member,
                        group: None,
                        presence: None,
                        activity: None,
                        activities: Default::default(),
                        roles: discord.roles(&guild, &user),
                        timed_out_until: None,
                        tag: None,
                        boosting_since: None,
                        id: user,
                        group_icon: None,
                        role_icon: None,
                        color_end: None,
                    })
                    .collect();
                let _ = events.send(Event::People(PeopleEvent::MemberMatches {
                    room,
                    query,
                    members,
                }));
            });
        }
        return None;
    }
    if let Command::People(PeopleCommand::MemberRows { room, first, last }) = command {
        if let (Ok(discord), Some((guild, channel))) = (discord, discord::parse_room(&room)) {
            discord.member_rows(guild, channel, first, last);
        }
        return None;
    }
    if let Command::People(PeopleCommand::ActivityFeed) = command {
        match discord {
            Ok(discord) => {
                tokio::spawn(activity_feed(discord.clone(), events.clone()));
            }
            Err(_) => {
                let _ = events.send(Event::People(PeopleEvent::ActivityFeed(Arc::default())));
            }
        }
        return None;
    }
    if let Command::People(PeopleCommand::ActivityPeople { room, users }) = command {
        if let (Ok(discord), Some((guild, channel))) = (discord, discord::parse_room(&room)) {
            let (discord, events) = (discord.clone(), events.clone());
            let (guild, channel) = (guild.to_owned(), channel.to_owned());
            tokio::spawn(async move {
                let people = discord.activity_people(&guild, &channel, &users).await;
                let _ = events.send(Event::People(PeopleEvent::ActivityPeople {
                    room,
                    people: people.into(),
                }));
            });
        }
        return None;
    }
    Some(command)
}
