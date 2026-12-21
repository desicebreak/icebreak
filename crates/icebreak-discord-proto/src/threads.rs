//! Threads and forum posts as the app's lists and cards show them, made
//! from a server's records.

use icebreak_model::{
    chat::{
        ForumTag, ListedThread, PostStarter, RecentMessage, ServerTag, ShownEmoji, ThreadPerson,
        notification_text,
    },
    ids::room_id,
};

use crate::marked::ChannelMarks;

/// Discord's epoch, in Unix milliseconds, from which snowflakes count.
pub const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// A thread of `server` with its `marks` as a list of its threads shows
/// it, naming people as `names` knows them; none for a channel that isn't a
/// thread.
pub fn listed_thread(
    server: &crate::ready::Server,
    names: &crate::message::Names,
    thread: &crate::ready::Channel,
    marks: ChannelMarks,
) -> Option<ListedThread> {
    let details = thread.thread.as_deref()?;
    let last = details
        .last_message
        .max(thread.id.parse().unwrap_or_default());
    let person = |user: &str| {
        Some(ThreadPerson {
            name: names.name(&server.id, user)?.to_owned(),
            avatar: names.avatar(Some(&server.id), user),
            color: server.color(names.roles(&server.id, user)),
        })
    };
    let recent = details
        .recent
        .as_deref()
        .map(|recent| recent_message(server, names, recent));
    Some(ListedThread {
        room: room_id(&server.id, &thread.id),
        name: thread.name.clone(),
        private: details.private,
        joined: details.joined,
        archived: details.archived,
        last,
        active_ms: snowflake_ms(last),
        owner: details.owner.as_deref().and_then(person),
        recent,
        members: details.members,
        member_avatars: details
            .member_preview
            .iter()
            .map(|user| names.avatar(Some(&server.id), user))
            .collect(),
        tags: details.tags.clone(),
        pinned: details.pinned,
        replies: details.messages,
        opened: marks.opened,
        unread: marks.opened && marks.unread,
        created_ms: snowflake_ms(thread.id.parse().unwrap_or_default()),
    })
}

/// When a snowflake was made, in Unix milliseconds.
pub fn snowflake_ms(snowflake: u64) -> u64 {
    (snowflake >> 22) + DISCORD_EPOCH
}

/// A thread's newest message in `server`, naming its author as `names`
/// knows them.
pub fn recent_message(
    server: &crate::ready::Server,
    names: &crate::message::Names,
    recent: &crate::ready::Recent,
) -> RecentMessage {
    RecentMessage {
        author: thread_person(server, names, &recent.author),
        tag: server_tag(names.server_tag(&recent.author).cloned()),
        text: one_line(&notification_text(
            &names.render(Some(server), &recent.content),
        )),
    }
}

/// Someone a forum's card or a list of threads names, as `names` knows
/// them in `server`; "Unknown" for someone it doesn't.
pub fn thread_person(
    server: &crate::ready::Server,
    names: &crate::message::Names,
    user: &str,
) -> ThreadPerson {
    ThreadPerson {
        name: names.name(&server.id, user).unwrap_or("Unknown").to_owned(),
        avatar: names.avatar(Some(&server.id), user),
        color: server.color(names.roles(&server.id, user)),
    }
}

/// A forum post's first message, as its card shows it.
pub fn post_starter(
    server: &crate::ready::Server,
    names: &crate::message::Names,
    starter: &crate::forum::Starter,
) -> PostStarter {
    PostStarter {
        author: thread_person(server, names, &starter.author),
        text: one_line(&notification_text(
            &names.render(Some(server), &starter.content),
        )),
        reaction: starter
            .reaction
            .as_ref()
            .map(|(emoji, count)| (shown_emoji(emoji), *count)),
        picture: starter.picture.clone(),
        spoiler: starter.spoiler,
    }
}

/// Text on one line, its runs of space as one.
pub fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A forum's emoji as a tag or a card shows it.
pub fn shown_emoji(emoji: &crate::forum::Emoji) -> ShownEmoji {
    use crate::forum::Emoji;
    match emoji {
        Emoji::Unicode(text) => ShownEmoji {
            text: text.clone(),
            picture: None,
        },
        Emoji::Custom { id, name } => ShownEmoji {
            text: format!(":{name}:"),
            picture: Some(crate::ready::custom_emoji(id, false, 48)),
        },
    }
}

/// The tags a forum's posts may take, in its order.
pub fn forum_tags(forum: &crate::forum::Forum) -> Vec<ForumTag> {
    forum
        .tags
        .iter()
        .map(|tag| ForumTag {
            id: tag.id.clone(),
            name: tag.name.clone(),
            emoji: tag.emoji.as_ref().map(shown_emoji),
            moderated: tag.moderated,
        })
        .collect()
}

/// The item of the last message read in a channel, from its snowflake.
pub fn read_item(last_read: u64) -> Option<String> {
    (last_read != 0).then(|| format!("d:{last_read}"))
}

/// A server tag as Icebreak's chat shows it.
pub fn server_tag(tag: Option<crate::message::Tag>) -> Option<ServerTag> {
    let tag = tag?;
    Some(ServerTag {
        text: tag.text,
        badge: tag.badge,
        guild: tag.guild,
    })
}
