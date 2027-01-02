use super::*;
use icebreak_model::chat::{
    ChannelMark, GroupAvatar, RequestPreview, ServerEvent, notification_text,
};

/// A DM or group DM as the DM list shows it.
pub(super) fn dm_room(snapshot: &Snapshot, dm: &Conversation, premium: u8, me: &str) -> ChatRoom {
    ChatRoom {
        id: room_id(PRIVATE, &dm.id),
        network: Network::Discord,
        capabilities: Network::Discord.capabilities(),
        name: dm.name.clone(),
        direct: true,
        voice: false,
        encrypted: false,
        members: dm.people as u64,
        unread: u64::from(dm.unread),
        mentions: dm.mentions,
        muted: dm.muted,
        last_read: read_item(dm.last_read),
        locked: false,
        join_locked: false,
        // Replying waits until the request is accepted.
        read_only: dm.request,
        can_attach: !dm.request,
        reacts: if dm.request {
            Reacts::None
        } else {
            Reacts::Any
        },
        voice_limit: None,
        slowmode: 0,
        slowed: false,
        timed_out_until: None,
        category: match (dm.request, dm.spam) {
            (_, true) => SPAM,
            (true, false) => REQUESTS,
            _ => "",
        }
        .into(),
        category_id: None,
        request: dm.request,
        person: dm.person.clone(),
        people: in_voice(snapshot, &dm.id),
        call_region: dm.call_region.clone(),
        ringing: dm
            .ringing
            .iter()
            .filter(|person| person.user_id != me)
            .map(voice_person)
            .collect(),
        incoming: dm.ringing.iter().any(|person| person.user_id == me),
        recipients: dm.members.clone(),
        avatar: dm.avatar.clone(),
        named: dm.named,
        group_avatars: dm.group_avatars.as_ref().map(|pair| {
            pair.clone().map(|member| GroupAvatar {
                id: member.id,
                name: member.name,
                avatar: member.avatar,
            })
        }),
        decoration: dm.decoration.clone(),
        nameplate: dm.nameplate.clone().map(|plate| Arc::new(plate.into())),
        style: dm.style.map(|style| Arc::new(style.into())),
        upload_limit: icebreak_discord_api::api::upload_limit(premium, None),
        presence: dm.presence.map(presence),
        activity: dm.activity.clone(),
        activities: dm.activities.clone(),
        parent: None,
        forum: false,
        mark: Default::default(),
        unlisted: false,
        tag: server_tag(dm.tag.clone()),
        official: dm.official,
        empty: dm.empty,
        preview: dm.preview.as_ref().map(|preview| {
            Box::new(RequestPreview {
                text: match (preview.text.trim(), preview.files) {
                    ("", 0) => String::new(),
                    ("", 1) => "Sent a file".into(),
                    ("", files) => format!("Sent {files} files"),
                    (text, _) => one_line(&notification_text(text)),
                },
                at: icebreak_discord_proto::message::snowflake_ms(&preview.id),
            })
        }),
        voice_started: None,
        // A DM has no permissions; see `ChatRoom::allowed`.
        allowed: Permissions::empty(),
    }
}

/// A server's channels to list, in Discord's order, and the server.
pub(super) fn server_rooms(
    snapshot: &Snapshot,
    server: &MarkedServer,
    show_hidden: bool,
    premium: u8,
) -> (Vec<ChatRoom>, ChatServer) {
    let me = snapshot.user_id.as_deref().unwrap_or_default();
    let text = server.text_channels().map(|channel| (false, channel));
    let voice = server.voice_channels().map(|channel| (true, channel));
    let mut listed: Vec<_> = text
        .chain(voice)
        .filter(|(_, channel)| show_hidden || channel.marks.access != Access::Hidden)
        .map(|(voice, channel)| (server.category_order_ref(channel.channel), voice, channel))
        .collect();
    let mut rooms = Vec::with_capacity(listed.len());
    listed.sort_unstable_by(|(cat_a, voice_a, a), (cat_b, voice_b, b)| {
        (*cat_a, *voice_a, a.position, a.id.as_str()).cmp(&(
            *cat_b,
            *voice_b,
            b.position,
            b.id.as_str(),
        ))
    });
    let viewing: HashSet<&str> = snapshot.viewing.iter().map(String::as_str).collect();
    // Threads list under their channels, as in Discord's client: those this
    // account is in that are still active, while they're new enough, unread
    // and not muted, or mention it; and those on screen.
    let mut threads: std::collections::HashMap<&str, Vec<MarkedChannel<'_>>> =
        std::collections::HashMap::new();
    for thread in server.threads() {
        let Some(details) = thread.thread.as_deref() else {
            continue;
        };
        let marks = thread.marks;
        let relevant = !marks.quiet || marks.unread && !marks.muted || marks.mentions > 0;
        let shown =
            details.joined && !details.archived && relevant || viewing.contains(thread.id.as_str());
        if shown
            && marks.access != Access::Hidden
            && let Some(parent) = thread.channel.parent.as_deref()
        {
            threads.entry(parent).or_default().push(thread);
        }
    }
    // Pinned channels list above the rest, as Discord's client lists them:
    // by their own position, voice channels after text ones.
    let mut pinned: Vec<_> = listed
        .iter()
        .filter(|(_, _, channel)| server.marks.notifications.of(&channel.id).pinned())
        .map(|&(_, voice, channel)| (voice, channel.position, &channel.channel.id))
        .collect();
    pinned.sort_unstable();
    let pinned = pinned
        .into_iter()
        .map(|(_, _, channel)| room_id(&server.id, channel))
        .collect();
    // With Show All Channels off, the list leaves out channels this account
    // doesn't follow directly or through their category, as Discord's
    // client does; pinned ones show above the rest all the same, and voice
    // ones left out list after the categories, as Discord's client lists
    // them.
    let follows_only = server.follows_only();
    let unlisted = |channel: &icebreak_discord_proto::ready::Channel| {
        follows_only
            && !server.marks.notifications.of(&channel.id).pinned()
            && !server
                .marks
                .notifications
                .follows(&channel.id, channel.parent.as_deref())
    };
    let mut channels = Vec::new();
    // Each category's room id, shared by its channels, and what this
    // account may do in it, by its channel id.
    let mut categories: Vec<(&str, Arc<str>, Permissions)> = server
        .categories
        .keys()
        .map(|category| {
            let held = (!me.is_empty())
                .then(|| server.category_permissions(category, me, &server.marks.roles))
                .flatten();
            let id = room_id(&server.id, category).into();
            (
                category.as_str(),
                id,
                held.map_or_else(Permissions::empty, allowed),
            )
        })
        .collect();
    categories.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for (_, voice, MarkedChannel { channel, marks }) in listed {
        let id = room_id(&server.id, &channel.id);
        let perms = channel_perms(server, channel, me);
        let category = server.category(channel);
        let category_id = category.and(channel.parent.as_deref()).and_then(|parent| {
            let at = categories
                .binary_search_by(|(known, ..)| (*known).cmp(parent))
                .ok()?;
            Some(categories[at].1.clone())
        });
        let category = category
            .map(|category| category.name.clone())
            .unwrap_or_default();
        rooms.push(if voice {
            let voice_members = snapshot
                .voice
                .get(&channel.id)
                .map_or(&[][..], Vec::as_slice);
            let voice_started = (!voice_members.is_empty())
                .then(|| snapshot.voice_started.get(&channel.id).copied())
                .flatten();
            ChatRoom {
                id: id.clone(),
                network: Network::Discord,
                capabilities: Network::Discord.capabilities(),
                name: channel.name.clone(),
                direct: false,
                voice: true,
                // Its chat isn't end-to-end encrypted, as no Discord
                // channel's is; its calls are, as `call_encrypted` says.
                encrypted: false,
                members: voice_members.len() as u64,
                unread: u64::from(marks.unread),
                mentions: marks.mentions,
                muted: marks.muted,
                last_read: read_item(marks.last_read),
                locked: marks.access == Access::Hidden,
                join_locked: marks.access != Access::Join,
                read_only: !may_send_with(server, perms),
                can_attach: may_attach_with(server, perms),
                reacts: reacts_with(server, channel, perms),
                voice_limit: channel.voice_limit,
                slowmode: channel.slowmode,
                slowed: slowed_with(channel, perms),
                timed_out_until: server.my_timeout.as_ref().map(|timeout| timeout.until),
                category,
                category_id,
                request: false,
                person: None,
                people: voice_members.iter().map(voice_person).collect(),
                voice_started,
                allowed: room_allowed_with(me, perms),
                ringing: vec![],
                recipients: Vec::new(),
                call_region: None,
                incoming: false,
                avatar: None,
                group_avatars: None,
                named: false,
                decoration: None,
                nameplate: None,
                style: None,
                presence: None,
                activity: None,
                activities: Default::default(),
                upload_limit: icebreak_discord_api::api::upload_limit(
                    premium,
                    Some(server.premium_tier),
                ),
                parent: None,
                forum: false,
                mark: mark(server, channel),
                unlisted: unlisted(channel),
                tag: None,
                official: false,
                empty: false,
                preview: None,
            }
        } else {
            ChatRoom {
                id: id.clone(),
                network: Network::Discord,
                capabilities: Network::Discord.capabilities(),
                name: channel.name.clone(),
                direct: false,
                voice: false,
                // Discord messages aren't end-to-end encrypted.
                encrypted: false,
                // Known for the channel whose member list is on screen.
                members: snapshot
                    .listed
                    .as_ref()
                    .filter(|(listed, _)| *listed == channel.id)
                    .map_or(0, |(_, count)| *count),
                unread: u64::from(marks.unread),
                mentions: marks.mentions,
                // Muted itself or through its category.
                muted: marks.muted,
                last_read: read_item(marks.last_read),
                locked: marks.access == Access::Hidden,
                voice_limit: None,
                join_locked: false,
                read_only: marks.access == Access::Locked,
                can_attach: may_attach_with(server, perms),
                reacts: reacts_with(server, channel, perms),
                slowmode: channel.slowmode,
                slowed: slowed_with(channel, perms),
                timed_out_until: server.my_timeout.as_ref().map(|timeout| timeout.until),
                category,
                category_id,
                request: false,
                person: None,
                people: vec![],
                ringing: vec![],
                recipients: Vec::new(),
                call_region: None,
                incoming: false,
                avatar: None,
                group_avatars: None,
                named: false,
                decoration: None,
                nameplate: None,
                style: None,
                presence: None,
                activity: None,
                activities: Default::default(),
                upload_limit: icebreak_discord_api::api::upload_limit(
                    premium,
                    Some(server.premium_tier),
                ),
                parent: None,
                forum: channel.forum.is_some(),
                mark: mark(server, channel),
                unlisted: unlisted(channel),
                tag: None,
                official: false,
                empty: false,
                preview: None,
                voice_started: None,
                allowed: room_allowed_with(me, perms),
            }
        });
        channels.push(id);
        // Each thread's channel is the room listed before the first of them.
        let parent = rooms.len() - 1;
        for thread in threads.remove(channel.id.as_str()).into_iter().flatten() {
            let room = thread_room(server, thread, &rooms[parent], me, premium);
            channels.push(room.id.clone());
            rooms.push(room);
        }
    }
    let server = ChatServer {
        id: server_id(&server.id),
        name: server.name.clone(),
        new_posts: new_posts::new_posts(server),
        channels,
        discord: true,
        muted: server.marks.muted,
        unavailable: server.unavailable,
        icon: server.icon.clone(),
        tag: server_tag(server.tag.clone()),
        // Index::update sets it, since a folder changes without its servers.
        folder: None,
        hide_muted: server.marks.notifications.hide_muted_channels,
        community: server.community,
        onboarding: server.onboarding,
        onboarding_needed: server.marks.onboarding_needed,
        pending_verification: server.marks.pending,
        afk_channel: server
            .afk_channel
            .as_deref()
            .map(|channel| room_id(&server.id, channel)),
        pinned,
        banner: server.banner.clone(),
        verified: server.verified,
        // Only those who may Manage Server hear of it, as in Discord's
        // client (its module 347951). The permissions are worked out only
        // for a server whose invites are paused.
        invites_paused_until: server
            .invites_paused(icebreak_text::clock::now_ms() / 1000)
            .filter(|_| {
                server.server_permissions(me, &server.marks.roles)
                    & icebreak_discord_proto::ready::permission::MANAGE_GUILD
                    != 0
            }),
        boosts: server.boost_bar.then_some(server.boosts),
        premium_tier: (server.premium_tier > 0).then_some(server.premium_tier),
        boost_count: server.boosts,
        events: server
            .events
            .iter()
            .map(|event| ServerEvent {
                id: event.id.clone(),
                name: event.name.clone(),
                start: icebreak_discord_proto::message::iso_ms(&event.start)
                    .map_or(0, |ms| i64::try_from(ms / 1000).unwrap_or(0)),
                location: event.location.clone(),
                active: event.status == 2,
                interested: event.interested,
            })
            .collect(),
        allowed: if me.is_empty() {
            Permissions::empty()
        } else {
            allowed(server.server_permissions(me, &server.marks.roles))
        },
        capabilities: Network::Discord.info().servers,
        category_allowed: categories
            .into_iter()
            .map(|(_, id, held)| (id, held))
            .collect(),
    };
    (rooms, server)
}

/// Computes a channel's effective permission bits once when needed.
fn channel_perms(
    server: &MarkedServer,
    channel: &icebreak_discord_proto::ready::Channel,
    me: &str,
) -> u64 {
    if !server.roles.is_empty() || !me.is_empty() || channel.slowmode > 0 {
        server.channel_permissions(channel, me, &server.marks.roles)
    } else {
        0
    }
}

fn may_send_with(server: &MarkedServer, perms: u64) -> bool {
    server.roles.is_empty() || perms & icebreak_discord_proto::ready::permission::SEND_MESSAGES != 0
}

fn may_attach_with(server: &MarkedServer, perms: u64) -> bool {
    server.roles.is_empty() || perms & icebreak_discord_proto::ready::permission::ATTACH_FILES != 0
}

fn slowed_with(channel: &icebreak_discord_proto::ready::Channel, perms: u64) -> bool {
    use icebreak_discord_proto::ready::permission::{
        BYPASS_SLOWMODE, MANAGE_CHANNELS, MANAGE_MESSAGES,
    };
    channel.slowmode > 0 && perms & (BYPASS_SLOWMODE | MANAGE_MESSAGES | MANAGE_CHANNELS) == 0
}

/// What `me` may do in a server's channel or thread, as its roles, the
/// channel's overwrites and a timeout say; nothing before the account is
/// known, as `Application::may` answers then.
fn room_allowed_with(me: &str, perms: u64) -> Permissions {
    if me.is_empty() {
        return Permissions::empty();
    }
    allowed(perms)
}

/// What reacting `me` may do in a server's channel or thread, as Discord's
/// client decides apart from sending: nothing while timed out, unless the
/// owner or an administrator, without Read Message History, or in an archived
/// thread that's locked or that `me` couldn't open again by sending in it;
/// any reaction with Add Reactions; and else only adding to those already
/// there.
#[cfg(test)]
pub(super) fn reacts(
    server: &MarkedServer,
    channel: &icebreak_discord_proto::ready::Channel,
    me: &str,
) -> Reacts {
    let perms = if server.roles.is_empty() {
        0
    } else {
        server.channel_permissions(channel, me, &server.marks.roles)
    };
    reacts_with(server, channel, perms)
}

fn reacts_with(
    server: &MarkedServer,
    channel: &icebreak_discord_proto::ready::Channel,
    perms: u64,
) -> Reacts {
    use icebreak_discord_proto::ready::permission::{
        ADD_REACTIONS, ALL, READ_MESSAGE_HISTORY, SEND_MESSAGES, SEND_MESSAGES_IN_THREADS,
    };
    // Without the server's roles, only the timeout is known.
    let permissions = if server.roles.is_empty() {
        ADD_REACTIONS | READ_MESSAGE_HISTORY | SEND_MESSAGES | SEND_MESSAGES_IN_THREADS
    } else {
        perms
    };
    let reopens = SEND_MESSAGES | SEND_MESSAGES_IN_THREADS;
    let shut = channel.thread.as_ref().is_some_and(|thread| {
        thread.archived && (thread.locked || permissions & reopens != reopens)
    });
    if server.my_timeout.is_some() && permissions != ALL
        || shut
        || permissions & READ_MESSAGE_HISTORY == 0
    {
        Reacts::None
    } else if permissions & ADD_REACTIONS != 0 {
        Reacts::Any
    } else {
        Reacts::Existing
    }
}

/// What a server channel's icon shows besides, as Discord's client marks
/// it: the rules channel above all, then its kind, and whether @everyone is
/// kept out of it or it's age-restricted.
pub(super) fn mark(
    server: &MarkedServer,
    channel: &icebreak_discord_proto::ready::Channel,
) -> ChannelMark {
    use icebreak_model::chat::MarkKind;
    ChannelMark {
        kind: if server.rules_channel.as_deref() == Some(channel.id.as_str()) {
            MarkKind::Rules
        } else if channel.announcement {
            MarkKind::Announcement
        } else if channel.media {
            MarkKind::Media
        } else if channel.stage {
            MarkKind::Stage
        } else {
            MarkKind::Plain
        },
        private: server.private(channel),
        age_restricted: channel.nsfw,
    }
}

/// A thread as it lists under `parent`, its channel's room.
pub(super) fn thread_room(
    server: &MarkedServer,
    thread: MarkedChannel<'_>,
    parent: &ChatRoom,
    me: &str,
    premium: u8,
) -> ChatRoom {
    let perms = channel_perms(server, &thread, me);
    ChatRoom {
        id: room_id(&server.id, &thread.id),
        network: Network::Discord,
        capabilities: Network::Discord.capabilities(),
        name: thread.name.clone(),
        direct: false,
        voice: false,
        encrypted: false,
        // Its member list is its channel's.
        members: 0,
        unread: u64::from(thread.marks.unread),
        mentions: thread.marks.mentions,
        muted: thread.marks.muted,
        last_read: read_item(thread.marks.last_read),
        locked: false,
        join_locked: false,
        // Locked, or this account may not write in threads here.
        read_only: thread.marks.access == Access::Locked,
        can_attach: may_attach_with(server, perms),
        reacts: reacts_with(server, &thread, perms),
        voice_limit: None,
        slowmode: thread.slowmode,
        slowed: slowed_with(&thread, perms),
        timed_out_until: server.my_timeout.as_ref().map(|timeout| timeout.until),
        category: parent.category.clone(),
        category_id: parent.category_id.clone(),
        request: false,
        person: None,
        people: vec![],
        ringing: vec![],
        recipients: Vec::new(),
        call_region: None,
        incoming: false,
        avatar: None,
        group_avatars: None,
        named: false,
        decoration: None,
        nameplate: None,
        style: None,
        presence: None,
        activity: None,
        activities: Default::default(),
        upload_limit: icebreak_discord_api::api::upload_limit(premium, Some(server.premium_tier)),
        parent: Some(parent.id.clone()),
        forum: false,
        mark: Default::default(),
        unlisted: parent.unlisted,
        tag: None,
        official: false,
        empty: false,
        preview: None,
        voice_started: None,
        allowed: room_allowed_with(me, perms),
    }
}
