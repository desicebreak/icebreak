//! Commands for Discord, the work they started that finished, and live
//! events, carried out on the channels.

use super::{
    guesses::Guess,
    render::{
        chat_member, found_in, mention_groups, notification, publish, publish_if_changed,
        send_topic, sent_id,
    },
    *,
};
use icebreak_discord_proto::server_settings::GuildSettings as DiscordSettings;
use icebreak_protocol::chat::ForwardFailure;

mod live_events;
mod results;
mod sends;

pub use live_events::live;
pub use results::finished;
use sends::{answer, forward, peek, send_poll, unreads};

/// Why a Discord command fails for a room that isn't Discord's.
pub(super) const NOT_DISCORD: &str = "That isn't a Discord room.";

/// Carries out a command [`Command::route`] sends to Discord. Opening any
/// room closes the open Discord channel. Without Discord, the error says
/// why, and Discord commands fail with it.
pub fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    channels: &mut Channels,
    done: &UnboundedSender<Done>,
    events: &UnboundedSender<Event>,
) {
    if matches!(
        command,
        Command::Room(RoomCommand::Open(_)) | Command::Room(RoomCommand::CloseRoom)
    ) {
        channels.close();
    }
    if let Command::Room(RoomCommand::Aside(room)) = command {
        aside(room, discord, channels, done, events);
        return;
    }
    if let Command::Room(RoomCommand::SendPoll { room, poll }) = command {
        send_poll(discord, room, poll, events);
        return;
    }
    if let Command::Apps(AppsCommand::DismissEphemeral { room, item }) = &command {
        if let (Ok(discord), Some(channel)) = (discord, channels.shown_mut(room))
            && channel.dismiss(item)
        {
            publish(channel, discord, done, events);
        }
        return;
    }
    if let Command::Room(RoomCommand::MarkRead { room, sync }) = &command {
        if let (Ok(discord), Some((guild, channel))) = (discord, discord::parse_room(room)) {
            discord.mark_read(guild, channel, *sync);
        }
        return;
    }
    if let Command::Room(RoomCommand::MarkUnread {
        room,
        last,
        mentions,
        sync,
    }) = &command
    {
        if let (Ok(discord), Some((_, channel))) = (discord, discord::parse_room(room)) {
            discord.mark_unread(channel, *last, *mentions, *sync);
        }
        return;
    }
    if let Command::Room(RoomCommand::Typing { room, typing }) = &command
        && Network::of(room) == Network::Discord
    {
        let now = Instant::now();
        let again = channels
            .typed
            .as_ref()
            .is_none_or(|(typed, at)| typed != room || now.duration_since(*at) >= TYPING_AGAIN);
        if !typing {
            channels.typed = None;
        } else if again
            && let (Ok(discord), Some((_, channel))) = (discord, discord::parse_room(room))
        {
            channels.typed = Some((room.clone(), now));
            let (discord, channel) = (discord.clone(), channel.to_owned());
            tokio::spawn(async move {
                if let Err(error) = discord.typing(&channel).await {
                    tracing::debug!(%error, "could not say this account is typing");
                }
            });
        }
        return;
    }
    if let Command::Room(RoomCommand::Peek { room }) = command {
        peek(room, discord, channels, events);
        return;
    }
    if let Command::Room(RoomCommand::Prefetch { room, read, sure }) = command {
        if let Ok(discord) = discord {
            let read = read.as_deref().and_then(discord::item_order);
            channels.guess(Guess { room, read }, sure, discord, done);
        }
        return;
    }
    if let Command::Room(RoomCommand::PrefetchInView { rooms }) = command {
        let guess = |(room, read): (String, Option<String>)| Guess {
            room,
            read: read.as_deref().and_then(discord::item_order),
        };
        channels.see(rooms.into_iter().map(guess).collect());
        return;
    }
    if let Command::Room(RoomCommand::Unreads { room, after }) = command {
        unreads(room, after, discord, channels, events);
        return;
    }
    let Some(command) = account::command(
        command,
        discord,
        &channels.searches,
        &channels.previews,
        events,
    ) else {
        return;
    };
    let Some(command) = own_profile::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::reporting::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::connected_apps::command(command, discord, events) else {
        return;
    };
    #[cfg(feature = "plugins")]
    let Some(command) = super::plugin_asks::command(command, discord, events) else {
        return;
    };
    let Some(command) = gifs::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::server_settings::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::server_settings::games::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::roles::command(command, discord, &channels.searches, events) else {
        return;
    };
    let Some(command) = super::overwrites::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::audit_log::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::people::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::expressions::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::stickers::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::top_emojis::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::interactions::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::ownership::command(command, discord, events) else {
        return;
    };
    let Some(command) = super::app_commands::command(command, discord, events) else {
        return;
    };
    let room = match &command {
        Command::Room(RoomCommand::Open(room))
        | Command::Room(RoomCommand::Send { room, .. })
        | Command::Room(RoomCommand::Edit { room, .. })
        | Command::Room(RoomCommand::React { room, .. })
        | Command::Room(RoomCommand::Reactors { room, .. })
        | Command::Room(RoomCommand::Vote { room, .. })
        | Command::Room(RoomCommand::EndPoll { room, .. })
        | Command::Room(RoomCommand::Voters { room, .. })
        | Command::Room(RoomCommand::RemoveReactor { room, .. })
        | Command::Room(RoomCommand::Delete { room, .. })
        | Command::Room(RoomCommand::Pin { room, .. })
        | Command::Room(RoomCommand::SuppressEmbeds { room, .. })
        | Command::Room(RoomCommand::Retry { room, .. })
        | Command::Room(RoomCommand::Cancel { room, .. })
        | Command::Media(MediaCommand::SaveAttachment { room, .. })
        | Command::Media(MediaCommand::CopyAttachment { room, .. })
        | Command::Media(MediaCommand::ViewImage { room, .. })
        | Command::Room(RoomCommand::VisibleMessages { room, .. })
        | Command::Room(RoomCommand::Earlier(room))
        | Command::Room(RoomCommand::Later(room))
        | Command::Room(RoomCommand::Around { room, .. })
        | Command::Room(RoomCommand::Present(room)) => room.clone(),
        Command::Room(RoomCommand::Answer { room, body }) => {
            answer(discord, room, body, events);
            return;
        }
        Command::Room(RoomCommand::Forward {
            request,
            room,
            item,
            target,
            note,
            silent,
        }) => {
            forward(
                discord,
                *request,
                (room, item),
                target,
                note,
                *silent,
                events,
            );
            return;
        }
        _ => return,
    };
    // Opening another network's room only closes the channel here.
    if Network::of(&room) != Network::Discord {
        return;
    }
    let discord = match discord {
        Ok(discord) => discord,
        Err(why) => {
            let _ = events.send(Event::Room(RoomEvent::RoomError {
                room: room.clone(),
                message: why.into(),
            }));
            // History asked for says it failed, so nothing waits on it.
            if let Some(direction) = direction(&command) {
                let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room,
                    direction,
                    history: History::Failed,
                }));
            }
            return;
        }
    };
    if let Command::Room(RoomCommand::Open(_)) = command {
        let _ = events.send(Event::Room(RoomEvent::MentionGroups {
            room: room.clone(),
            groups: mention_groups(discord, &room),
        }));
        // The member list follows as Live::Members, unless Discord sends none.
        // DMs have no server member list to wait for.
        if discord::parse_room(&room).is_some_and(|(guild, _)| guild != discord::DM_GUILD) {
            let (late, waiting) = (room.clone(), done.clone());
            tokio::spawn(async move {
                tokio::time::sleep(MEMBERS_WAIT).await;
                let _ = waiting.send(Done::MembersLate { room: late });
            });
        }
        // Show any kept messages immediately (stale-while-revalidate) and
        // refresh when live events may have been missed.
        if let Some(mut channel) = channels.reopen(&room) {
            discord.view(&channel.guild, Some(&channel.channel));
            if channel.loaded {
                publish(&mut channel, discord, done, events);
            }
            if !channel.synced {
                channel.refresh(discord, done);
            } else {
                let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room: room.clone(),
                    direction: Direction::Latest,
                    history: channel.history(),
                }));
            }
            send_topic(&mut channel, discord, events, true);
            channels.open = Some(channel);
            return;
        }
        match OpenChannel::open(discord, &room, false, done, channels.previews.clone()) {
            // The member list follows as Live::Members.
            Some(mut channel) => {
                send_topic(&mut channel, discord, events, true);
                channels.open = Some(channel);
            }
            None => {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: "Could not open this Discord channel.".into(),
                }));
            }
        }
        return;
    }
    // Discord ends the typing a message follows.
    if matches!(command, Command::Room(RoomCommand::Send { .. })) {
        channels.typed = None;
    }
    let Some(channel) = channels.shown_mut(&room) else {
        let again = "Open this conversation again, then retry.";
        let _ = match command {
            Command::Room(RoomCommand::Send { room, body, .. }) => {
                events.send(Event::Room(RoomEvent::SendResult {
                    room,
                    body,
                    result: Err(again),
                }))
            }
            Command::Room(RoomCommand::Edit { room, item, .. }) => {
                events.send(Event::Room(RoomEvent::EditResult {
                    room,
                    item,
                    result: Err(again.into()),
                }))
            }
            command => match direction(&command) {
                Some(direction) => events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room,
                    direction,
                    history: History::Failed,
                })),
                None => Ok(()),
            },
        };
        return;
    };
    match command {
        Command::Room(RoomCommand::VisibleMessages { items, at_end, .. }) => {
            let moved = channel.visible(items);
            if (at_end && channel.let_go_above_view()) || moved {
                publish(channel, discord, done, events);
            }
        }
        Command::Room(RoomCommand::Send {
            room,
            body,
            reply,
            options,
            files,
        }) => {
            let result = channel.send(discord, done, body.clone(), reply, options, files);
            publish(channel, discord, done, events);
            let _ = events.send(Event::Room(RoomEvent::SendResult { room, body, result }));
        }
        Command::Room(RoomCommand::Edit { room, item, body }) => {
            if let Err(error) = channel.edit(discord, done, item.clone(), body) {
                let _ = events.send(Event::Room(RoomEvent::EditResult {
                    room,
                    item,
                    result: Err(error.into()),
                }));
            }
        }
        Command::Room(RoomCommand::React { item, key, .. }) => {
            channel.react(discord, done, &item, &key);
        }
        Command::Room(RoomCommand::Reactors {
            item,
            key,
            after,
            limit,
            ..
        }) => channel.reactors(discord, events, item, key, after, limit),
        Command::Room(RoomCommand::Vote { item, answers, .. }) => {
            channel.vote(discord, done, &item, answers);
        }
        Command::Room(RoomCommand::EndPoll { item, .. }) => channel.end_poll(discord, done, &item),
        Command::Room(RoomCommand::Voters {
            item,
            answer,
            after,
            limit,
            ..
        }) => channel.voters(discord, events, item, answer, after, limit),
        Command::Room(RoomCommand::RemoveReactor {
            item, key, user, ..
        }) => channel.remove_reactor(discord, done, &item, &key, user),
        Command::Room(RoomCommand::Delete { item, .. }) => channel.delete(discord, done, &item),
        Command::Room(RoomCommand::Pin { item, pinned, .. }) => {
            channel.pin(discord, done, &item, pinned);
        }
        Command::Room(RoomCommand::SuppressEmbeds { item, .. }) => {
            channel.suppress_embeds(discord, done, &item);
        }
        Command::Room(RoomCommand::Retry { item, .. }) => {
            channel.retry(discord, done, &item);
            publish(channel, discord, done, events);
        }
        Command::Room(RoomCommand::Cancel { room, item }) => {
            if channel.cancel(&item) {
                publish(channel, discord, done, events);
            } else {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room,
                    message: "That message is still sending, so it can't be cancelled.".into(),
                }));
            }
        }
        Command::Media(MediaCommand::SaveAttachment {
            item, index, path, ..
        }) => channel.save(discord, done, &item, index, path),
        Command::Media(MediaCommand::CopyAttachment { item, index, .. }) => {
            channel.copy(discord, done, &item, index);
        }
        Command::Media(MediaCommand::ViewImage {
            request,
            item,
            index,
            ..
        }) => channel.view_image(discord, done, request, item, index),
        Command::Room(RoomCommand::Earlier(room)) if !channel.earlier(discord, done) => {
            let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                room,
                direction: Direction::Earlier,
                history: channel.history(),
            }));
        }
        // No window shows, or it reached the newest messages kept, which
        // show with it now.
        Command::Room(RoomCommand::Later(room)) if !channel.later(discord, done) => {
            publish(channel, discord, done, events);
            let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                room,
                direction: Direction::Later,
                history: channel.history(),
            }));
        }
        Command::Room(RoomCommand::Around { room, item }) => match discord::item_order(&item) {
            Some(order) => {
                if !channel.around(discord, done, order) {
                    let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                        room,
                        direction: if channel.latest_due(discord) {
                            Direction::Kept
                        } else {
                            Direction::Around
                        },
                        history: channel.history(),
                    }));
                    publish(channel, discord, done, events);
                }
            }
            None => {
                let _ = events.send(Event::Room(RoomEvent::RoomError {
                    room: room.clone(),
                    message: "Icebreak couldn't find that message.".into(),
                }));
                let _ = events.send(Event::Room(RoomEvent::HistoryLoaded {
                    room,
                    direction: Direction::Around,
                    history: History::Failed,
                }));
                publish(channel, discord, done, events);
            }
        },
        Command::Room(RoomCommand::Present(_)) => {
            channel.present();
            if channel.loaded {
                publish(channel, discord, done, events);
            }
        }
        _ => {}
    }
}

/// Shows a thread beside the open channel, in place of any shown before,
/// or with none, stops.
fn aside(
    room: Option<String>,
    discord: Result<&Discord, &str>,
    channels: &mut Channels,
    done: &UnboundedSender<Done>,
    events: &UnboundedSender<Event>,
) {
    let shown = channels.aside.as_ref();
    if room.is_some() && room.as_ref() == shown.map(|shown| &shown.room) {
        return;
    }
    if let (Some(shown), Ok(discord)) = (shown, discord) {
        discord.beside(&shown.guild, None);
    }
    channels.close_aside();
    let (Some(room), Ok(discord)) = (room, discord) else {
        return;
    };
    // Show kept messages immediately (stale-while-revalidate) while refreshing
    // if live events may have been missed.
    let channel = match channels.reopen(&room) {
        Some(mut channel) => {
            discord.beside(&channel.guild, Some(&channel.channel));
            if !channel.synced {
                channel.refresh(discord, done);
            }
            Some(channel)
        }
        None => OpenChannel::open(discord, &room, true, done, channels.previews.clone()),
    };
    let Some(mut channel) = channel else {
        let _ = events.send(Event::Room(RoomEvent::RoomError {
            room,
            message: "Could not open this Discord thread.".into(),
        }));
        return;
    };
    if channel.loaded {
        publish(&mut channel, discord, done, events);
    }
    channels.aside = Some(channel);
}

/// Which history a command asks for, if any.
fn direction(command: &Command) -> Option<Direction> {
    match command {
        Command::Room(RoomCommand::Earlier(_)) => Some(Direction::Earlier),
        Command::Room(RoomCommand::Later(_)) => Some(Direction::Later),
        Command::Room(RoomCommand::Around { .. }) => Some(Direction::Around),
        _ => None,
    }
}
