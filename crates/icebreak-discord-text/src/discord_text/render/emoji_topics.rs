use super::*;

/// The custom emoji in a message's text and reactions.
#[cfg(test)]
pub(in super::super) fn custom_emoji(message: &Message) -> Vec<CustomEmoji> {
    custom_emoji_with(message, emoji_in(&message.content))
}

/// Extends `found` (the custom emoji already parsed from `message.content`)
/// with custom emoji from the message's components, reactions, and poll answers.
pub(in super::super) fn custom_emoji_with(
    message: &Message,
    mut found: Vec<CustomEmoji>,
) -> Vec<CustomEmoji> {
    for card in &message.components {
        for text in card.texts().chain(card.rows.iter().flat_map(button_emoji)) {
            for emoji in emoji_in(text) {
                if !found.iter().any(|known| known.id == emoji.id) {
                    found.push(emoji);
                }
            }
        }
    }
    let reactions = message.reactions.iter().filter_map(|reaction| {
        let (_, id) = reaction.emoji.split_once(':')?;
        Some((&reaction.key, id, reaction.animated))
    });
    let answers = message
        .poll
        .iter()
        .flat_map(|poll| &poll.answers)
        .filter_map(|answer| {
            let (key, id) = answer.emoji.as_ref()?;
            Some((key, id.as_deref()?, false))
        });
    // A reaction's emoji moves as its reaction says, so a plugin's emoji menu
    // and the chip's picture know it.
    for (key, id, animated) in reactions.chain(answers) {
        if !found.iter().any(|known| known.id == id) {
            found.push(CustomEmoji {
                text: key.clone(),
                id: id.to_owned(),
                animated,
                usable: true,
                picture: icebreak_discord_proto::ready::custom_emoji(
                    id,
                    animated,
                    icebreak_model::chat::EMOJI_PICTURE_SIZE,
                ),
            });
        }
    }
    found
}

/// A reply quote's first line as plain text, with the Discord custom emoji
/// that appear in it (each once, with its static or animated picture URL).
pub(in super::super) fn reply_snippet(
    names: &Names,
    server: Option<&icebreak_discord_proto::ready::Server>,
    content: &str,
) -> (String, Vec<CustomEmoji>) {
    reply_snippet_with(|text| names.render(server, text), content)
}

pub(super) fn reply_snippet_with(
    render: impl FnOnce(&str) -> String,
    content: &str,
) -> (String, Vec<CustomEmoji>) {
    let hidden = icebreak_text::spoiler::hide(content);
    icebreak_model::chat::reply_snippet(&render(&hidden), emoji_in(&hidden))
}

/// The custom emoji in Discord's markup, each once, in order, outside code.
pub(in super::super) fn emoji_in(content: &str) -> Vec<CustomEmoji> {
    let mut found: Vec<CustomEmoji> = Vec::new();
    for (_, tag) in discord_markdown::tags(content) {
        let discord_markdown::Tag::Emoji { name, id, animated } = tag else {
            continue;
        };
        if found.iter().any(|known| known.id == id) {
            continue;
        }
        found.push(CustomEmoji {
            text: format!(":{name}:"),
            // Its address says whether it moves, which is how its frames come:
            // Discord serves an animated emoji as a GIF and a still one as a PNG.
            picture: icebreak_discord_proto::ready::custom_emoji(
                id,
                animated,
                icebreak_model::chat::EMOJI_PICTURE_SIZE,
            ),
            id: id.to_owned(),
            animated,
            usable: true,
        });
    }
    found
}

/// Sends the open server channel's topic, as [`RoomEvent::Topic`], when it
/// opens (`opened`), and after that when the topic changes, or the names
/// of people it mentions do.
pub(in super::super) fn send_topic(
    channel: &mut OpenChannel,
    discord: &Discord,
    events: &UnboundedSender<Event>,
    opened: bool,
) {
    if channel.guild == icebreak_discord_proto::ready::PRIVATE {
        return;
    }
    let snapshot = discord.snapshots().borrow().clone();
    let server = snapshot
        .servers
        .iter()
        .find(|server| server.id == channel.guild)
        .map(|server| &*server.server);
    let raw = server
        .and_then(|server| {
            server
                .text_channels
                .iter()
                .find(|known| known.id == channel.channel)
        })
        .and_then(|known| known.topic.clone());
    let names = raw
        .as_deref()
        .filter(|raw| raw.contains("<@"))
        .map_or(0, |_| discord.names_version());
    let sent = (raw, names);
    if !opened && channel.topic_sent.as_ref() == Some(&sent) {
        return;
    }
    let topic = sent.0.as_deref().map(|raw| topic(discord, server, raw));
    channel.topic_sent = Some(sent);
    let _ = events.send(Event::Room(RoomEvent::Topic {
        room: channel.room.clone(),
        topic,
    }));
}

/// A channel's topic, from Discord's markup, as Icebreak shows it.
pub(super) fn topic(
    discord: &Discord,
    server: Option<&icebreak_discord_proto::ready::Server>,
    raw: &str,
) -> Arc<Topic> {
    let Rendered {
        body,
        mentions,
        marks,
        emoji,
    } = rendered(discord, server, raw);
    Arc::new(Topic {
        body,
        mentions,
        marks,
        emoji,
    })
}

/// A forum's topic, its post guidelines, by server and channel id.
pub(in super::super) fn forum_topic(
    discord: &Discord,
    guild: &str,
    forum: &str,
) -> Option<Arc<Topic>> {
    let snapshot = discord.snapshots().borrow().clone();
    let server = snapshot.servers.iter().find(|server| server.id == guild)?;
    let raw = server.channel(forum)?.topic.clone()?;
    Some(topic(discord, Some(server), &raw))
}

/// The roles a message in a server channel may mention, after @everyone and @here
/// for those allowed them, then the channels it may link with `#`.
pub(in super::super) fn mention_groups(discord: &Discord, room: &str) -> Vec<MentionGroup> {
    let Some((guild, channel)) = discord::parse_room(room) else {
        return vec![];
    };
    let snapshot = discord.snapshots().borrow().clone();
    let Some(server) = snapshot.servers.iter().find(|server| server.id == guild) else {
        return vec![];
    };
    // A voice channel's chat may mention everyone too.
    let everyone = server
        .channel(channel)
        .is_some_and(|known| known.marks.mention_everyone);
    let mut groups = Vec::new();
    if everyone {
        for name in ["everyone", "here"] {
            groups.push(MentionGroup {
                name: name.into(),
                mention: format!("@{name}"),
                color: None,
                channel: false,
                voice: false,
            });
        }
    }
    groups.extend(
        server
            .mentionable(everyone)
            .into_iter()
            .map(|(id, name, color)| MentionGroup {
                name,
                mention: format!("<@&{id}>"),
                color,
                channel: false,
                voice: false,
            }),
    );
    // Its text and voice channels this account can see, in Discord's order.
    let text = server.text_channels().map(|known| (known, false));
    let voice = server.voice_channels().map(|known| (known, true));
    groups.extend(
        text.chain(voice)
            .filter(|(known, _)| known.marks.access != Access::Hidden)
            .map(|(known, voice)| MentionGroup {
                name: known.channel.name.clone(),
                mention: format!("<#{}>", known.channel.id),
                color: None,
                channel: true,
                voice,
            }),
    );
    groups
}
