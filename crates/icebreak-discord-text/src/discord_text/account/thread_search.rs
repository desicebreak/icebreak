use super::*;

pub(super) fn thread_search(
    command: Command,
    discord: Result<&Discord, &str>,
    previews: &SharedPreviews,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::Room(RoomCommand::Threads {
        room,
        query,
        tags,
        match_all,
        offset,
    }) = command
    {
        let place = discord::parse_room(&room)
            .map(|(guild, channel)| (guild.to_owned(), channel.to_owned()));
        match (discord, place) {
            (Ok(discord), Some((guild, channel))) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let mut starters = vec![];
                    let result = match discord
                        .threads(&guild, &channel, query.as_deref(), &tags, match_all, offset)
                        .await
                    {
                        Ok(page) => {
                            let snapshot = discord.snapshots().borrow().clone();
                            let names = snapshot.names.read();
                            let threads = snapshot
                                .servers
                                .iter()
                                .find(|server| server.id == guild)
                                .map(|server| {
                                    starters = post_starters(server, &names, &page.starters);
                                    page.threads
                                        .iter()
                                        .filter_map(|thread| {
                                            // A page's threads have no marks.
                                            discord::listed_thread(
                                                server,
                                                &names,
                                                thread,
                                                Default::default(),
                                            )
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            Ok((threads, page.more))
                        }
                        Err(error) => {
                            tracing::warn!(error = format!("{error:#}"), "could not list threads");
                            Err(format!("Couldn't load the threads: {error}"))
                        }
                    };
                    let _ = events.send(Event::Room(RoomEvent::Threads {
                        room,
                        query,
                        tags,
                        offset,
                        result,
                        starters,
                    }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::Threads {
                    room,
                    query,
                    tags,
                    offset,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                    starters: vec![],
                }));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::StartThread {
        room,
        message,
        name,
        private,
        location,
    }) = command
    {
        let place = discord::parse_room(&room)
            .map(|(guild, channel)| (guild.to_owned(), channel.to_owned()));
        let message = message
            .as_deref()
            .and_then(|item| item.strip_prefix("d:"))
            .map(str::to_owned);
        match (discord, place) {
            (Ok(discord), Some((guild, channel))) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let result = discord
                        .start_thread(
                            &guild,
                            &channel,
                            message.as_deref(),
                            &name,
                            private,
                            location,
                        )
                        .await
                        .map(|thread| discord::room_id(&guild, &thread))
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not start a thread"
                            );
                            format!("Couldn't start the thread: {error}")
                        });
                    let _ = events.send(Event::Room(RoomEvent::ThreadStarted { room, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::ThreadStarted {
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::PostInForum {
        room,
        title,
        tags,
        body,
        files,
    }) = command
    {
        let place =
            discord::parse_room(&room).map(|(guild, forum)| (guild.to_owned(), forum.to_owned()));
        match (discord, place) {
            (Ok(discord), Some((guild, forum))) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let files = files
                        .into_iter()
                        .map(|file| icebreak_discord_api::api::LocalFile {
                            name: super::open_channel::upload_name(&file.name, file.spoiler),
                            path: file.path,
                            size: None,
                            description: file.description,
                        })
                        .collect();
                    let result = discord
                        .post_in_forum(&guild, &forum, &title, &tags, &body, files)
                        .await
                        .map(|post| discord::room_id(&guild, &post))
                        .map_err(|error| {
                            tracing::warn!(
                                error = format!("{error:#}"),
                                "could not post in a forum"
                            );
                            format!("Couldn't create the post: {error}")
                        });
                    let _ = events.send(Event::Room(RoomEvent::ForumPosted { room, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::ForumPosted {
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::ViewForum { room }) = &command {
        if let (Ok(discord), Some((guild, forum))) = (discord, discord::parse_room(room)) {
            // Its posts come with the server's threads; it has no member list.
            discord.view(guild, None);
            // Its topic is the guidelines the form for a post shows.
            let topic = super::render::forum_topic(discord, guild, forum);
            let _ = events.send(Event::Room(RoomEvent::Topic {
                room: room.clone(),
                topic,
            }));
        }
        return None;
    }
    if let Command::Room(RoomCommand::Posts { room, posts }) = command {
        let place =
            discord::parse_room(&room).map(|(guild, forum)| (guild.to_owned(), forum.to_owned()));
        match (discord, place) {
            (Ok(discord), Some((guild, forum))) => {
                let (discord, events) = (discord.clone(), events.clone());
                tokio::spawn(async move {
                    let ids: Vec<&str> = posts
                        .iter()
                        .filter_map(|post| Some(discord::parse_room(post)?.1))
                        .collect();
                    let result = match discord.posts(&guild, &forum, &ids).await {
                        Ok(found) => {
                            let snapshot = discord.snapshots().borrow().clone();
                            let names = snapshot.names.read();
                            Ok(snapshot
                                .servers
                                .iter()
                                .find(|server| server.id == guild)
                                .map(|server| post_starters(server, &names, &found))
                                .unwrap_or_default())
                        }
                        Err(error) => {
                            tracing::warn!(error = format!("{error:#}"), "could not load posts");
                            Err(format!("Couldn't load the posts: {error}"))
                        }
                    };
                    let _ = events.send(Event::Room(RoomEvent::Posts { room, result }));
                });
            }
            (discord, _) => {
                let _ = events.send(Event::Room(RoomEvent::Posts {
                    room,
                    result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
                }));
            }
        }
        return None;
    }
    if let Command::Room(RoomCommand::CloseThreads) = command {
        if let Ok(discord) = discord {
            discord.forget_listed_threads();
        }
        return None;
    }
    if let Command::Room(RoomCommand::Search {
        place,
        query,
        sort,
        offset,
    }) = command
    {
        // A DM is searched on its own, and a server as a whole.
        let scope = discord::parse_room(&place)
            .map(|(guild, channel)| (guild.to_owned(), Some(channel.to_owned())))
            .or_else(|| discord::parse_server(&place).map(|guild| (guild.to_owned(), None)));
        let found = {
            let query = query.clone();
            move |result| {
                Event::Room(RoomEvent::Found {
                    place: place.clone(),
                    query: query.clone(),
                    sort,
                    offset,
                    result,
                })
            }
        };
        match (discord, scope) {
            (Ok(discord), Some((guild, channel))) => {
                let (discord, events) = (discord.clone(), events.clone());
                let previews = previews.clone();
                tokio::spawn(async move {
                    let indexing = || {
                        let _ = events.send(found(Ok(Searched::Indexing { again: true })));
                    };
                    let sort = match sort {
                        SearchSort::Newest => icebreak_discord_proto::search::Sort::Newest,
                        SearchSort::Oldest => icebreak_discord_proto::search::Sort::Oldest,
                        SearchSort::Relevant => icebreak_discord_proto::search::Sort::Relevant,
                    };
                    let searched = discord
                        .search(&guild, channel.as_deref(), &query, sort, offset, &indexing)
                        .await;
                    let result = match searched {
                        Ok(icebreak_discord_api::service::Searched::Found(page)) => {
                            let mut hits = hits_in(&discord, &guild, &page.messages, &page.threads);
                            let mut found: Vec<_> = hits
                                .iter_mut()
                                .map(|hit| std::mem::take(&mut hit.message))
                                .collect();
                            with_previews(&discord, &previews, &page.messages, &mut found).await;
                            for (hit, message) in hits.iter_mut().zip(found) {
                                hit.message = message;
                            }
                            Ok(Searched::Page {
                                total: page.total,
                                hits,
                                words: page.words,
                                indexing_older: page.indexing_older,
                            })
                        }
                        Ok(icebreak_discord_api::service::Searched::Indexing) => {
                            Ok(Searched::Indexing { again: false })
                        }
                        Err(error) => {
                            tracing::warn!(error = format!("{error:#}"), "could not search");
                            Err(error.to_string())
                        }
                    };
                    let _ = events.send(found(result));
                });
            }
            (discord, _) => {
                let _ = events.send(found(Err(discord.err().unwrap_or(NOT_DISCORD).into())));
            }
        }
        return None;
    }
    Some(command)
}
