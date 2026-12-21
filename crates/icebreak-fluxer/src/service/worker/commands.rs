use super::*;

impl Worker {
    /// Carries out a command from the window.
    ///
    /// Every operation goes through the account's own session, its own limits
    /// and the caller's transport, so two accounts on one instance never share
    /// a header, a bucket or a wait.
    pub fn carry_out(
        &mut self,
        command: &Command,
        transport: &dyn Transport,
        socket: &mut dyn Socket,
    ) -> Event {
        match command {
            Command::Send { room, body, reply } => self
                .account
                .send(transport, room, body, reply.as_ref())
                .map(Event::Sent)
                .unwrap_or_else(failed),
            Command::Edit { room, item, body } => self
                .account
                .edit(transport, room, item, body)
                .map(Event::Edited)
                .unwrap_or_else(failed),
            Command::Delete { room, item } => self
                .account
                .delete(transport, room, item)
                .map(|()| Event::Deleted {
                    room: room.clone(),
                    item: item.clone(),
                })
                .unwrap_or_else(failed),
            Command::React { room, item, emoji } | Command::Unreact { room, item, emoji } => {
                let added = matches!(command, Command::React { .. });
                let done = if added {
                    self.account.react(transport, room, item, emoji)
                } else {
                    self.account.unreact(transport, room, item, emoji)
                };
                done.map_or_else(
                    |error| Event::ReactFailed {
                        room: room.clone(),
                        item: item.clone(),
                        emoji: emoji.clone(),
                        added,
                        reason: error.to_string(),
                    },
                    |()| Event::Nothing,
                )
            }
            Command::Typing { room } => self
                .account
                .typing(transport, room)
                .map(|()| Event::Nothing)
                .unwrap_or_else(failed),
            Command::MarkRead { room, item } => self
                .account
                .mark_read(transport, room, item)
                .map(|()| Event::Nothing)
                .unwrap_or_else(failed),
            Command::Open { room, guild } => {
                self.account.open_room(room.clone());
                if let Some(guild) = guild {
                    // Opening a room subscribes to the members you can see in
                    // it, which is how a member list comes without the guild's.
                    let request = crate::gateway::commands::LazyRequest::open(
                        guild.as_str().to_owned(),
                        room.as_str().to_owned(),
                        0,
                        99,
                    );
                    let _ = self
                        .connection
                        .send(socket, crate::gateway::Command::LazyRequest(request));
                }
                Event::Nothing
            }
            Command::Logout => self
                .account
                .logout(transport)
                .map(|()| Event::Nothing)
                .unwrap_or_else(failed),
            Command::Pins { room } => Event::Pins {
                room: room.clone(),
                result: self
                    .account
                    .pins(transport, room)
                    .map_err(|error| error.to_string()),
            },
            Command::Close => {
                self.account.close_room_everywhere();
                Event::Nothing
            }
            Command::Search(asked) => Event::Searched {
                asked: asked.clone(),
                result: self
                    .account
                    .search(transport, asked)
                    .map_err(|error| error.to_string()),
            },
            Command::Threads { guild } => self
                .account
                .threads(transport, guild)
                .map(Event::Threads)
                .unwrap_or_else(failed),
            Command::CreateThread {
                channel,
                name,
                private,
            } => self
                .account
                .create_thread(transport, channel, name, *private)
                .map(Event::ThreadCreated)
                .unwrap_or_else(failed),
            Command::JoinThread { channel, join } => {
                let joined = if *join {
                    self.account.join_thread(transport, channel)
                } else {
                    self.account.leave_thread(transport, channel)
                };
                joined.map(|()| Event::Nothing).unwrap_or_else(failed)
            }
            Command::Expressions { guild } => self
                .account
                .expressions(transport, guild)
                .map(|(emoji, stickers)| Event::Expressions { emoji, stickers })
                .unwrap_or_else(failed),
            Command::Discover {
                query,
                category,
                offset,
            } => Event::Discovered {
                query: query.clone(),
                category: *category,
                offset: *offset,
                result: self
                    .account
                    .discover(transport, query, *category, *offset)
                    .map_err(|error| error.to_string()),
            },
            Command::JoinGuild { guild } => Event::Joined {
                guild: guild.clone(),
                failed: self
                    .account
                    .join_discovered(transport, guild)
                    .err()
                    .map(|error| error.to_string()),
            },
            Command::Gifs { query } => Event::Gifs {
                query: query.clone(),
                result: self
                    .account
                    .gifs(transport, query)
                    .map_err(|error| error.to_string()),
            },
            // A guild list on its own names servers with nothing in them, so
            // each guild's channels are read too: that is what makes its rooms.
            // A list read a page at a time shares one bucket, so the second
            // guild's channels can meet a limit the first guild did not: waiting
            // it out is what makes a whole account's rooms arrive rather than
            // its first guild's.
            // The guilds first, then their channels: the guilds are one call,
            // and each guild's channels is another, so a limit met here is met
            // on the first list rather than halfway through the second.
            Command::Rooms => match self.account.guilds(transport) {
                Ok(guilds) => {
                    let mut first_failure: Option<String> = None;
                    let read: Vec<crate::model::Guild> = guilds
                        .into_iter()
                        .map(|guild| match self.account.channels(transport, &guild.id) {
                            Ok(channels) => crate::model::Guild { channels, ..guild },
                            // One unreadable guild leaves the rest of the list
                            // intact rather than emptying it, and the first
                            // reason is reported: a guild with no rooms would
                            // otherwise look like an empty server.
                            // A guild list is read one guild at a time through
                            // one bucket, so the second guild can meet a limit the
                            // first did not: it is waited out and asked once more,
                            // because a server that lists nothing looks like an
                            // empty one rather than a busy instance.
                            Err(Error::RateLimited { retry_after_ms, .. }) => {
                                std::thread::sleep(std::time::Duration::from_millis(
                                    retry_after_ms.min(5_000),
                                ));
                                match self.account.channels(transport, &guild.id) {
                                    Ok(channels) => crate::model::Guild { channels, ..guild },
                                    Err(error) => {
                                        if first_failure.is_none() {
                                            first_failure = Some(format!("{error}"));
                                        }
                                        guild
                                    }
                                }
                            }
                            Err(error) => {
                                if first_failure.is_none() {
                                    first_failure = Some(format!("{error}"));
                                }
                                guild
                            }
                        })
                        .collect();
                    // A direct message is a room of its own, so it is read
                    // beside the guilds rather than under one of them: an
                    // instance that cannot list them leaves the guilds alone.
                    let direct = self.account.direct_messages(transport).unwrap_or_default();
                    Event::Rooms {
                        guilds: read,
                        direct,
                        failed: first_failure,
                    }
                }
                Err(error) => failed(error),
            },
            Command::Members { guild } => self
                .account
                .members(
                    transport,
                    guild,
                    &Page {
                        // The instance's own page size, followed for ten
                        // pages: a sidebar lists a thousand people, and a
                        // limit larger than the route allows is refused rather
                        // than clamped.
                        limit: 100,
                        // After a user id, from the first: a member list is
                        // read forwards, as Fluxer pages it, where a message
                        // list starts at its newest and pages back.
                        cursor: Some(Cursor::After("0".to_owned())),
                    },
                    10,
                )
                .map(|listed| Event::Members {
                    guild: guild.clone(),
                    members: listed
                        .iter()
                        .filter_map(|member| {
                            crate::model::read::<crate::model::Member>("member", member).ok()
                        })
                        .collect(),
                })
                .unwrap_or_else(failed),
            Command::Picture { url } => match self.account.picture(transport, url) {
                Ok(data) => Event::Picture {
                    url: url.clone(),
                    data,
                },
                Err(error) => failed(error),
            },
            Command::History { room, before } => {
                // One page at a time: scrolling back is a page older than the
                // oldest already shown, and a fresh room is the newest page.
                let page = match before {
                    Some(oldest) => Page {
                        limit: HISTORY_PAGE,
                        cursor: Some(Cursor::Before(oldest.as_str().to_owned())),
                    },
                    None => Page::first(HISTORY_PAGE),
                };
                let media = self
                    .account
                    .discovered()
                    .endpoints
                    .media
                    .as_str()
                    .trim_end_matches('/')
                    .to_owned();
                self.account
                    .history(transport, room, &page, 1)
                    .map(|messages| Event::History {
                        room: room.clone(),
                        before: before.clone(),
                        messages,
                        media,
                    })
                    .unwrap_or_else(failed)
            }
        }
    }
}
