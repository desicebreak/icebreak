use super::*;

/// Converts an optional guild id to `None` when it is `PRIVATE`, matching
/// `Names::avatar`/`decoration`/`style` conventions.
pub(in super::super) fn guild_id(guild: Option<&str>) -> Option<&str> {
    guild.filter(|guild| *guild != icebreak_discord_proto::ready::PRIVATE)
}

/// The name and avatar shown together on a post or its reply quote, using an
/// already-held [`Names`] read guard.
pub(in super::super) fn author_with(
    names: &Names,
    guild: Option<&str>,
    id: &str,
    name: &str,
    webhook: Option<&icebreak_discord_proto::message::Webhook>,
) -> (String, String) {
    if let Some(webhook) = webhook {
        return (name.to_owned(), webhook.avatar(id));
    }
    (
        names
            .name(guild.unwrap_or(icebreak_discord_proto::ready::PRIVATE), id)
            .unwrap_or(name)
            .to_owned(),
        names.avatar(guild_id(guild), id),
    )
}

pub(in super::super) fn message_author_with(
    names: &Names,
    guild: Option<&str>,
    message: &Message,
) -> (String, String) {
    author_with(
        names,
        guild,
        &message.author_id,
        &message.author,
        message.webhook.as_deref(),
    )
}

/// A new Discord message as a notification: who wrote it, by their name in the server,
/// and what it says, or what it carries when it has no text.
pub(in super::super) fn notification(
    discord: &Discord,
    guild: Option<&str>,
    message: &Message,
) -> Notification {
    let snapshot = discord.snapshots().borrow().clone();
    let server = guild.and_then(|guild| snapshot.servers.iter().find(|server| server.id == guild));
    // A message of components says what its first text does.
    let text = match message.content.as_str() {
        "" => message
            .components
            .iter()
            .flat_map(icebreak_discord_proto::components::Card::texts)
            .next()
            .unwrap_or_default(),
        content => content,
    };
    let ((author, avatar), rendered_text, (reply_author_id, reply_author)) =
        discord.with_names(|names| {
            let author = message_author_with(names, guild, message);
            let rendered_text = names.render(server.map(|server| &*server.server), text);
            // Who the message it replies to is by, by their name where it was sent.
            let reply_author = match &message.reply {
                Some(icebreak_discord_proto::message::Reply::Message {
                    author_id,
                    author,
                    webhook: Some(_),
                    ..
                }) => (author_id.clone(), author.clone()),
                Some(icebreak_discord_proto::message::Reply::Message {
                    author_id, author, ..
                }) => (
                    author_id.clone(),
                    names
                        .name(
                            guild.unwrap_or(icebreak_discord_proto::ready::PRIVATE),
                            author_id,
                        )
                        .map_or_else(|| author.clone(), str::to_owned),
                ),
                _ => (String::new(), String::new()),
            };
            (author, rendered_text, reply_author)
        });
    let mut body =
        icebreak_model::chat::notification_text(&icebreak_text::spoiler::hide(&rendered_text));
    if body.is_empty() {
        body = if message
            .attachments
            .iter()
            .any(|attachment| attachment.shown == Shown::Sticker)
        {
            "Sent a sticker".into()
        } else if message
            .attachments
            .iter()
            .any(|attachment| attachment.image)
        {
            "Sent a picture".into()
        } else if !message.attachments.is_empty() {
            "Sent a file".into()
        } else if let Some(poll) = &message.poll {
            // As Discord's client says it.
            format!("[poll] {}", poll.question)
        } else if let Some(title) = message.embeds.iter().find_map(|embed| embed.title.clone()) {
            title
        } else {
            "Sent a message".into()
        };
    }
    Notification {
        room: crate::discord::room_id(
            guild.unwrap_or(icebreak_discord_proto::ready::PRIVATE),
            &message.channel_id,
        ),
        author,
        author_id: message.author_id.clone(),
        message: format!("d:{}", message.id),
        body,
        avatar: Some(avatar),
        mention: message.mentions_me(
            snapshot.user_id.as_deref().unwrap_or_default(),
            server.map(|server| &*server.marks),
        ),
        silent: message.flags & SUPPRESS_NOTIFICATIONS != 0,
        reply_author_id,
        reply_author,
    }
}

/// The message flag of one sent @silent.
pub(super) const SUPPRESS_NOTIFICATIONS: u64 = 1 << 12;

/// A message as a pinned message or a search result shows it: who wrote
/// it, by their name, avatar and role colour in `server`, or for a DM with
/// none, their own; when; and what it says, and the files it carries.
/// [`with_previews`] brings its pictures.
pub(in super::super) fn found(
    discord: &Discord,
    server: Option<&icebreak_discord_proto::ready::Server>,
    message: &Message,
) -> ChatMessage {
    let guild = server.map(|server| server.id.as_str());
    discord.with_names(|names| {
        let (author, avatar) = message_author_with(names, guild, message);
        let ordinary = message.system.is_none();
        let timestamp = message.timestamp();
        let Rendered {
            body,
            mentions,
            marks,
            emoji,
        } = rendered_with(names, server, &message.content);
        let notice = chat_notice(names, guild, server, message);
        let body = match notice
            .as_ref()
            .map(|notice| notice.text.as_str())
            .or(message.system.as_deref())
        {
            Some(system) => system_body(&author, system),
            None => body,
        };
        let guild_ref = guild_id(guild);
        let roles = server.map(|server| names.roles(&server.id, &message.author_id));
        ChatMessage {
            id: format!("d:{}", message.id),
            item: format!("d:{}", message.id),
            application_id: message.application_id.clone(),
            flags: message.flags,
            sender: discord::sender_id(&message.author_id),
            spoilers: true,
            avatar: Some(avatar),
            decoration: names.decoration(guild_ref, &message.author_id),
            style: names
                .style(guild_ref, &message.author_id)
                .map(|style| Arc::new(style.into())),
            color: server
                .zip(roles)
                .and_then(|(server, roles)| server.color(roles)),
            color_end: server
                .zip(roles)
                .and_then(|(server, roles)| server.gradient(roles)),
            bot: message.bot,
            webhook: message.webhook.is_some(),
            body,
            author,
            formatted: ordinary,
            time: icebreak_text::clock::time(timestamp),
            timestamp,
            edited: message.edited,
            attachments: message
                .attachments
                .iter()
                .filter(|attachment| attachment.shown == Shown::Message)
                .map(|attachment| Attachment {
                    name: attachment.name.clone(),
                    size: attachment.size,
                    image: attachment.image,
                    dimensions: attachment.dimensions,
                    preview: None,
                    preview_failed: false,
                    placement: Placement::Message,
                    from_embed: attachment.from_embed,
                    spoiler: attachment.spoiler,
                    video: attachment.video_url.is_some(),
                    audio: attachment.audio,
                    gif: super::gifs::favorite_gif(attachment),
                    url: Some(
                        attachment
                            .link_url
                            .clone()
                            .unwrap_or_else(|| attachment.url.clone()),
                    ),
                    description: attachment.description.clone(),
                })
                .collect(),
            mentions,
            marks,
            emoji: custom_emoji_with(message, emoji),
            left_out: message.left_out.clone().unwrap_or_default(),
            // Shown, not voted in: its author can't end it from here either.
            poll: message.poll.as_ref().map(|poll| chat_poll(poll, false)),
            voice: chat_voice(message),
            notice,
            used: used_command(names, guild, server, message).map(Box::new),
            ..Default::default()
        }
    })
}

/// The line above an app's answer: who used which command, in `guild`'s
/// names and `server`'s colours, unless it quotes a message instead, as
/// one to a message's command or a button does.
pub(in super::super) fn used_command(
    names: &Names,
    guild: Option<&str>,
    server: Option<&icebreak_discord_proto::ready::Server>,
    message: &Message,
) -> Option<icebreak_model::chat::UsedCommand> {
    if message.reply.is_some() {
        return None;
    }
    let interaction = message.interaction.as_ref()?;
    let name = interaction.name.as_deref()?;
    let user = interaction.user_id.as_str();
    let named = |user: &str, fallback: &str| {
        names
            .name(
                guild.unwrap_or(icebreak_discord_proto::ready::PRIVATE),
                user,
            )
            .unwrap_or(fallback)
            .to_owned()
    };
    // The deprecated object, without a type, answers a slash command.
    let slash = interaction
        .command_type
        .is_none_or(|kind| kind == icebreak_discord_proto::message::CHAT_INPUT);
    Some(icebreak_model::chat::UsedCommand {
        user: named(user, &interaction.user),
        sender: discord::sender_id(user),
        avatar: (!user.is_empty()).then(|| names.avatar(guild_id(guild), user)),
        color: server.and_then(|server| server.color(names.roles(&server.id, user))),
        name: if slash {
            format!("/{name}")
        } else {
            name.to_owned()
        },
        // The picker finds a command by its own name, without its
        // subcommands'.
        slash: slash.then(|| name.split(' ').next().unwrap_or(name).to_owned()),
        target: interaction
            .target_user
            .as_ref()
            .map(|(target, fallback)| named(target, fallback)),
    })
}

/// A Discord voice message's recording, as its card shows it.
pub(in super::super) fn chat_voice(
    message: &Message,
) -> Option<icebreak_model::chat::VoiceMessage> {
    message
        .voice
        .as_ref()
        .map(|voice| icebreak_model::chat::VoiceMessage {
            duration_ms: voice.duration_ms,
            waveform: voice.waveform.clone(),
        })
}

/// A Discord message's notice, as the timeline marks it. `guild` is the
/// message's server, none in a DM; `server` is that server as far as it's
/// known, which tells a forum post's renaming from a thread's.
pub(in super::super) fn chat_notice(
    names: &Names,
    guild: Option<&str>,
    server: Option<&icebreak_discord_proto::ready::Server>,
    message: &Message,
) -> Option<icebreak_model::chat::Notice> {
    use icebreak_discord_proto::message::Notice;
    use icebreak_model::chat::NoticeKind;
    let group = guild.is_none();
    let resolve = |target: &Option<(String, String)>| {
        target.as_ref().map(|(id, fallback)| {
            let name = names
                .name(guild.unwrap_or(icebreak_discord_proto::ready::PRIVATE), id)
                .map_or_else(|| fallback.clone(), str::to_owned);
            (id.clone(), name)
        })
    };
    let (kind, text) = match message.notice.as_ref()? {
        Notice::Pinned(id) => (
            NoticeKind::Pinned(id.as_ref().map(|id| format!("d:{id}"))),
            message.system.clone()?,
        ),
        Notice::Joined => (NoticeKind::Joined, message.system.clone()?),
        Notice::ThreadStarted => (NoticeKind::ThreadStarted, message.system.clone()?),
        Notice::Call => (NoticeKind::Call, message.system.clone()?),
        Notice::PollResult => (NoticeKind::PollResult, message.system.clone()?),
        Notice::RecipientAdd(target) => {
            let target = resolve(target);
            let place = if group { "group" } else { "thread" };
            let text = match target.as_ref() {
                Some((_, name)) => format!("added {name} to the {place}."),
                None => format!("added someone to the {place}."),
            };
            (NoticeKind::RecipientAdd { target, group }, text)
        }
        Notice::RecipientRemove(target) => {
            let target = resolve(target);
            let place = if group { "group" } else { "thread" };
            let text = match target.as_ref() {
                Some((_, name)) => format!("removed {name} from the {place}."),
                None => format!("left the {place}."),
            };
            (NoticeKind::RecipientRemove { target, group }, text)
        }
        // As Discord's client words it: only a group's has a full stop.
        Notice::ChannelNameChange(name) => {
            let post = !group
                && server
                    .and_then(|server| server.parent(server.channel(&message.channel_id)?))
                    .is_some_and(|parent| parent.forum.is_some());
            let text = match (group, post) {
                (true, _) if name.is_empty() => "removed the custom group name.".to_owned(),
                (true, _) => format!("changed the group name: {name}."),
                (false, true) => format!("changed the post title: {name}"),
                (false, false) => format!("changed the channel name: {name}"),
            };
            (
                NoticeKind::ChannelNameChange {
                    name: name.clone(),
                    group,
                    post,
                },
                text,
            )
        }
        Notice::ChannelIconChange => (
            NoticeKind::ChannelIconChange,
            "changed the group icon.".to_owned(),
        ),
    };
    Some(icebreak_model::chat::Notice { kind, text })
}

/// What a notice, such as a pin or a call, says: its author's name, then
/// what they did. A closed poll's says "Ann's poll".
pub(in super::super) fn system_body(author: &str, system: &str) -> String {
    if system.starts_with('\'') {
        format!("{author}{system}")
    } else {
        format!("{author} {system}")
    }
}

/// A Discord poll as a message shows it; `own` is this account's, which
/// may end it.
pub(in super::super) fn chat_poll(poll: &icebreak_discord_proto::message::Poll, own: bool) -> Poll {
    Poll {
        question: poll.question.clone(),
        answers: poll
            .answers
            .iter()
            .map(|answer| PollAnswer {
                id: answer.id,
                text: answer.text.clone(),
                emoji: answer.emoji.as_ref().map(|(key, _)| key.clone()),
                votes: answer.votes,
                mine: answer.me,
            })
            .collect(),
        expiry: poll.expiry.map(|expiry| expiry / 1000),
        finalized: poll.finalized,
        multiselect: poll.multiselect,
        can_end: own && !poll.finalized,
    }
}
