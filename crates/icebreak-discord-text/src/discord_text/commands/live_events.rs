use super::*;

/// Applies a gateway event to the open channel and those kept. Missed
/// events reload the open one; the others load again when next opened.
pub fn live(
    event: Result<Live, RecvError>,
    discord: &Discord,
    channels: &mut Channels,
    done: &UnboundedSender<Done>,
    events: &UnboundedSender<Event>,
) {
    // A plugin that subscribed hears of it here, where the gateway's own
    // messages become this conversation's: one relaxed load while none did.
    #[cfg(feature = "plugins")]
    super::plugins_observed(&event, discord, channels, events);
    // An app's answer to a command is its own event, and the interaction layer
    // takes it before the rest of the gateway's do.
    let event = match event.map(|live| super::interactions::live(live, events)) {
        Ok(Some(live)) => Ok(live),
        Ok(None) => return,
        Err(missed) => Err(missed),
    };
    if super::account::saved::live(&event, discord, events) {
        return;
    }
    if let Ok(Live::ActivityFeedStale { refresh_after_ms }) = &event {
        let wait = discord.activity_feed_stale_wait(*refresh_after_ms);
        let events = events.clone();
        tokio::spawn(async move {
            tokio::time::sleep(wait).await;
            let _ = events.send(Event::People(PeopleEvent::ActivityFeedDue));
        });
        return;
    }
    if let Ok(Live::FavoriteGifs(favorites)) = &event {
        let _ = events.send(Event::Expressions(ExpressionEvent::FavoriteGifs(Ok(
            gifs::favorites(favorites),
        ))));
        tokio::spawn(icebreak_discord_api::service::keep_favorite_gifs(
            favorites.clone(),
        ));
        return;
    }
    if let Ok(Live::MfaRequired { id, methods }) = &event {
        let methods = methods
            .iter()
            .map(|&method| super::server_settings::method(method))
            .collect();
        let _ = events.send(Event::Account(
            Network::Discord,
            AccountEvent::MfaRequired { id: *id, methods },
        ));
        return;
    }
    if let Ok(Live::ServerSettings { guild, settings }) = &event {
        let _ = events.send(Event::Server(ServerEvent::ServerSettingsChanged {
            server: discord::server_id(guild),
            settings: Box::new(super::server_settings::guild_settings(
                DiscordSettings::clone(settings),
            )),
        }));
        return;
    }
    if let Ok(Live::ServerRole { guild, role }) = &event {
        let _ = events.send(Event::Server(ServerEvent::ServerRoleChanged {
            server: discord::server_id(guild),
            role: Box::new(super::roles::detail((**role).clone(), 0)),
        }));
        return;
    }
    if let Ok(Live::ServerBan { guild, ban, banned }) = &event {
        let _ = events.send(Event::Server(ServerEvent::ServerBan {
            server: discord::server_id(guild),
            ban: Box::new(super::server_settings::ban((**ban).clone())),
            banned: *banned,
        }));
        return;
    }
    if let Ok(Live::ServerStickers { guild, stickers }) = &event {
        let _ = events.send(Event::Server(ServerEvent::ServerStickers {
            server: discord::server_id(guild),
            stickers: stickers
                .iter()
                .cloned()
                .map(super::expressions::server_sticker)
                .collect(),
        }));
        return;
    }
    if let Ok(Live::ServerRoleDeleted { guild, role }) = &event {
        let _ = events.send(Event::Server(ServerEvent::ServerRoleDeleted {
            server: discord::server_id(guild),
            role: role.clone(),
        }));
        return;
    }
    if let Ok(Live::PlacesUsed(places)) = &event {
        let places = account::places_used(places.clone());
        let _ = events.send(Event::Expressions(ExpressionEvent::PlacesUsed(Ok(places))));
        return;
    }
    if let Ok(Live::Emojis(emojis)) = &event {
        let _ = events.send(Event::Expressions(ExpressionEvent::DiscordEmojis(
            account::emojis(emojis.clone()),
        )));
        return;
    }
    if let Ok(Live::Captcha(page)) = &event {
        let _ = events.send(Event::Account(
            Network::Discord,
            AccountEvent::Captcha(page.clone()),
        ));
        return;
    }
    if let Ok(Live::Notify { guild, message }) = &event {
        let _ = events.send(Event::Notify(notification(
            discord,
            guild.as_deref(),
            message,
        )));
        return;
    }
    if let Ok(Live::Typing {
        guild,
        channel,
        user,
        name,
    }) = &event
    {
        // Nobody blocked is seen typing.
        if discord.snapshots().borrow().blocked.contains(user) {
            return;
        }
        let room = discord::room_id(
            guild
                .as_deref()
                .unwrap_or(icebreak_discord_proto::ready::PRIVATE),
            channel,
        );
        channels.started_typing(&room, user, name, Instant::now() + TYPING, events);
        return;
    }
    // A message ends its author's typing.
    if let Ok(Live::Created(message)) = &event
        && !channels.typing.is_empty()
    {
        let room = discord::room_id(
            message
                .guild_id
                .as_deref()
                .unwrap_or(icebreak_discord_proto::ready::PRIVATE),
            &message.channel_id,
        );
        if let Some(typing) = channels.typing.get_mut(&room)
            && typing.remove(&message.author_id).is_some()
        {
            channels.typing_changed(&room, events);
        }
    }
    match &event {
        Ok(event) => channels.follow(event),
        // Behind on live events, the kept channels load again when opened.
        Err(_) => channels.missed(),
    }
    // The thread beside the open channel follows as it does.
    if let Some(aside) = channels.aside.as_mut() {
        match &event {
            Ok(Live::Members { .. } | Live::Names) => {
                if aside.names_changed(discord) {
                    publish_if_changed(aside, discord, done, events);
                }
            }
            Ok(event) => {
                if aside.live(event) {
                    publish(aside, discord, done, events);
                }
            }
            Err(_) => aside.refresh(discord, done),
        }
    }
    let Some(channel) = channels.open.as_mut() else {
        return;
    };
    match event {
        Ok(Live::Members {
            channel: id,
            members,
            rows,
        }) => {
            if id == channel.channel || id == channel.members_of {
                let room = channel.room.clone();
                let members = members.into_iter().map(chat_member).collect();
                let _ = events.send(match rows {
                    Some(rows) => Event::People(PeopleEvent::MemberRows {
                        room,
                        members,
                        rows: icebreak_model::chat::MemberRows {
                            total: rows.total,
                            headings: rows.headings,
                            members: rows.members,
                        },
                    }),
                    None => Event::People(PeopleEvent::Members {
                        room,
                        members: Ok(members),
                    }),
                });
            }
            // The list taught Names its members' roles and nicknames, which
            // the messages show: their authors' colours follow.
            if channel.names_changed(discord) {
                publish_if_changed(channel, discord, done, events);
            }
        }
        Ok(Live::Names) => {
            if channel.names_changed(discord) {
                publish_if_changed(channel, discord, done, events);
            }
        }
        Ok(event) => {
            if channel.live(&event) {
                publish(channel, discord, done, events);
            }
        }
        Err(_) => channel.refresh(discord, done),
    }
}
