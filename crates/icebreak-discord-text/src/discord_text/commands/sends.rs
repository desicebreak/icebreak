use super::*;

/// Forwards a Discord message to another Discord conversation, as Discord's
/// client does, then sends `note` there. Discord turns down a forward
/// between networks.
/// Posts a poll in a Discord conversation, as [`RoomEvent::PollPosted`] says.
pub(super) fn send_poll(
    discord: Result<&Discord, &str>,
    room: String,
    poll: icebreak_model::chat::NewPoll,
    events: &UnboundedSender<Event>,
) {
    let place =
        discord::parse_room(&room).map(|(guild, channel)| [guild, channel].map(str::to_owned));
    let (discord, Some([guild, channel])) = (discord, place) else {
        let _ = events.send(Event::Room(RoomEvent::PollPosted {
            room,
            result: Err(NOT_DISCORD.into()),
        }));
        return;
    };
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            let _ = events.send(Event::Room(RoomEvent::PollPosted {
                room,
                result: Err(why.into()),
            }));
            return;
        }
    };
    let poll = icebreak_discord_api::api::NewPoll {
        question: poll.question,
        answers: poll
            .answers
            .into_iter()
            .map(|answer| icebreak_discord_api::api::NewAnswer {
                text: answer.text,
                emoji: answer.emoji,
            })
            .collect(),
        hours: poll.hours,
        multiselect: poll.multiselect,
    };
    let events = events.clone();
    tokio::spawn(async move {
        let result = discord
            .send_poll(&guild, &channel, &poll)
            .await
            .map_err(|error| format!("Couldn't post the poll: {error}"));
        let _ = events.send(Event::Room(RoomEvent::PollPosted { room, result }));
    });
}

pub(super) fn forward(
    discord: Result<&Discord, &str>,
    request: u64,
    (room, item): (&str, &str),
    target: &str,
    note: &Option<String>,
    silent: bool,
    events: &UnboundedSender<Event>,
) {
    let fail = |why: String| {
        let _ = events.send(Event::Room(RoomEvent::Forwarded {
            request,
            room: target.to_owned(),
            result: Err(ForwardFailure::Forward(why)),
        }));
    };
    let discord = match discord {
        Ok(discord) => discord,
        Err(why) => return fail(why.into()),
    };
    let (Some((guild, channel)), Some((target_guild, target_channel))) =
        (discord::parse_room(room), discord::parse_room(target))
    else {
        return fail("Forwarding doesn't cross between Discord and Matrix.".into());
    };
    let Some(id) = sent_id(item) else {
        return fail("You can forward that message once it has been sent.".into());
    };
    // Checked first, so a message too long to add isn't forwarded without it.
    let limit = super::max_chars(discord);
    if note
        .as_ref()
        .is_some_and(|note| note.chars().count() > limit)
    {
        return fail(format!(
            "The message you added is over {} characters.",
            if limit > MAX_CHARS { "4,000" } else { "2,000" }
        ));
    }
    let (discord, events) = (discord.clone(), events.clone());
    let (source, place) = (
        [guild, channel, id].map(str::to_owned),
        [target_guild, target_channel].map(str::to_owned),
    );
    let (room, note) = (target.to_owned(), note.clone());
    tokio::spawn(async move {
        let [guild, channel, id] = &source;
        let [target_guild, target] = &place;
        let mut result = discord
            .forward((guild, channel, id), (target_guild, target), silent)
            .await
            .map_err(|error| {
                tracing::warn!(error = format!("{error:#}"), "could not forward a message");
                ForwardFailure::Forward(error.to_string())
            });
        if let (Ok(()), Some(note)) = (&result, note) {
            result = discord
                .send_forward_note((target_guild, target), &note, silent)
                .await
                .map_err(|error| {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not send a forward's note"
                    );
                    ForwardFailure::Note(error.to_string())
                });
        }
        let _ = events.send(Event::Room(RoomEvent::Forwarded {
            request,
            room,
            result,
        }));
    });
}

/// Sends a notification's answer to a channel that needn't be open.
pub(super) fn answer(
    discord: Result<&Discord, &str>,
    room: &str,
    body: &str,
    events: &UnboundedSender<Event>,
) {
    if Network::of(room) != Network::Discord {
        return;
    }
    let tell = |events: &UnboundedSender<Event>, result| {
        let (room, body) = (room.to_owned(), body.to_owned());
        let _ = events.send(Event::Room(RoomEvent::Answered { room, body, result }));
    };
    let place =
        discord::parse_room(room).map(|(guild, channel)| [guild, channel].map(str::to_owned));
    let (discord, [guild, channel]) = match (discord, place) {
        (Ok(discord), Some(place)) => (discord.clone(), place),
        (Err(why), _) => return tell(events, Err(why.into())),
        (_, None) => return tell(events, Err(NOT_DISCORD.into())),
    };
    let (room, body, events) = (room.to_owned(), body.to_owned(), events.clone());
    tokio::spawn(async move {
        let nonce = icebreak_discord_proto::message::nonce();
        let options = icebreak_discord_api::api::Sending {
            nonce: &nonce,
            reply: None,
            ping_reply: false,
            silent: false,
        };
        let result = discord
            .send(&guild, &channel, &body, options, Vec::new())
            .await
            .map(drop)
            .map_err(|error| {
                tracing::warn!(error = format!("{error:#}"), "could not send an answer");
                error.to_string()
            });
        let _ = events.send(Event::Room(RoomEvent::Answered { room, body, result }));
    });
}

/// Shows a channel's newest messages to peek at, without opening it or
/// reading it: from the channel kept in memory while it's up to date, or
/// else asked of Discord once, keeping nothing. No pictures are fetched for
/// them; those kept already show.
pub(super) fn peek(
    room: String,
    discord: Result<&Discord, &str>,
    channels: &mut Channels,
    events: &UnboundedSender<Event>,
) {
    let place =
        discord::parse_room(&room).map(|(guild, channel)| (guild.to_owned(), channel.to_owned()));
    let (Ok(discord), Some((guild, channel))) = (discord, place) else {
        let _ = events.send(Event::Room(RoomEvent::Peeked {
            room,
            result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
        }));
        return;
    };
    let previews = channels.previews.clone();
    if let Some(kept) = channels
        .get_mut(&room)
        .and_then(|kept| kept.newest(icebreak_model::chat::PEEK_MESSAGES))
    {
        let result = Ok(peeked(discord, &room, &kept, &previews));
        let _ = events.send(Event::Room(RoomEvent::Peeked { room, result }));
        return;
    }
    let (discord, events) = (discord.clone(), events.clone());
    tokio::spawn(async move {
        let result = match discord
            .peek(&guild, &channel, icebreak_model::chat::PEEK_MESSAGES)
            .await
        {
            Ok(messages) => Ok(peeked(&discord, &room, &messages, &previews)),
            Err(error) => {
                tracing::debug!(error = format!("{error:#}"), "could not peek at a channel");
                Err(error.to_string())
            }
        };
        let _ = events.send(Event::Room(RoomEvent::Peeked { room, result }));
    });
}

/// Shows a room's unread messages in the inbox, without opening it or
/// reading it: the oldest [`icebreak_model::chat::INBOX_UNREADS`] after the last
/// item read there, asked of Discord, keeping nothing. Their pictures show
/// as a peek's do.
pub(super) fn unreads(
    room: String,
    after: Option<String>,
    discord: Result<&Discord, &str>,
    channels: &Channels,
    events: &UnboundedSender<Event>,
) {
    let place =
        discord::parse_room(&room).map(|(guild, channel)| (guild.to_owned(), channel.to_owned()));
    let (Ok(discord), Some((guild, channel))) = (discord, place) else {
        let _ = events.send(Event::Room(RoomEvent::Unreads {
            room,
            result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
        }));
        return;
    };
    let after = after
        .as_deref()
        .and_then(discord::item_order)
        .map(|id| id.to_string());
    let previews = channels.previews.clone();
    let (discord, events) = (discord.clone(), events.clone());
    tokio::spawn(async move {
        let result = match discord
            .unreads(
                &guild,
                &channel,
                after.as_deref(),
                icebreak_model::chat::INBOX_UNREADS,
            )
            .await
        {
            Ok((messages, more)) => Ok(icebreak_model::chat::UnreadPage {
                messages: peeked(&discord, &room, &messages, &previews),
                more,
            }),
            Err(error) => {
                tracing::debug!(
                    error = format!("{error:#}"),
                    "could not load a room's unreads"
                );
                Err(error.to_string())
            }
        };
        let _ = events.send(Event::Room(RoomEvent::Unreads { room, result }));
    });
}

/// Messages peeked at, as found messages show: their pictures only when
/// the shared previews hold them, and their names otherwise.
pub(super) fn peeked(
    discord: &Discord,
    room: &str,
    messages: &[Message],
    previews: &channels::SharedPreviews,
) -> Vec<ChatMessage> {
    let mut found = found_in(discord, room, messages);
    let mut previews = previews
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    for (message, found) in messages.iter().zip(&mut found) {
        let attachments = message
            .attachments
            .iter()
            .filter(|attachment| attachment.shown == Shown::Message);
        for (attachment, shown) in attachments.zip(&mut found.attachments) {
            if !(shown.image || shown.video) {
                continue;
            }
            shown.preview = attachment
                .preview_url
                .as_deref()
                .and_then(|url| previews.get(url));
            shown.preview_failed = shown.preview.is_none();
        }
    }
    found
}
