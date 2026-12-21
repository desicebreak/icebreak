//! The views of the account, rooms, messages and call that a guest reads.

use super::*;

/// The call this account is in, as `voice.state` answers it and the
/// `voice_state` event carries it, or nothing outside a call.
///
/// What the call panel shows and nothing else: who is there, who talks, who
/// shares a screen or a camera, and this account's own mute. No picture, no
/// audio and no device leaves through it.
pub fn voice_view(
    state: &icebreak_model::voice::State,
) -> Option<icebreak_plugin_api::call::VoiceView> {
    use icebreak_model::voice::{CameraPhase, Phase};
    use icebreak_plugin_api::call::{VoicePerson, VoiceView};
    let room = state.room.clone()?;
    let phase = match state.phase {
        Phase::Disconnected | Phase::Leaving => return None,
        Phase::Joining => "joining",
        Phase::Connected => "connected",
        Phase::Reconnecting => "reconnecting",
    };
    let server = icebreak_model::ids::parse_room(&room)
        .map(|(guild, _)| guild.to_owned())
        .filter(|guild| guild != icebreak_model::ids::DM_GUILD);
    let watching = state.watching.first().map(|watching| {
        state
            .participants
            .iter()
            .find(|person| person.id == watching.user)
            .map_or_else(|| watching.user.clone(), |person| person.person.clone())
    });
    Some(VoiceView {
        room,
        name: state.name.clone(),
        server,
        phase: phase.to_owned(),
        muted: state.muted,
        deafened: state.deafened,
        streaming: state.sharing.is_some(),
        video: state.camera_phase == CameraPhase::On,
        watching,
        people: state
            .participants
            .iter()
            .take(VoiceView::MAX_PEOPLE)
            .map(|person| VoicePerson {
                id: person.person.clone(),
                name: person.user.clone(),
                own: person.local,
                muted: person.muted,
                deafened: person.deafened,
                server_muted: person.server_muted,
                speaking: person.speaking,
                streaming: person.streaming,
                video: person.video.is_some(),
            })
            .collect(),
    })
}

/// What builds before one id per kind gave as the account's id on Discord:
/// `people.get` of it is still the account.
pub(super) const OLD_ACCOUNT: &str = "Discord";

/// The server a room id belongs to, for Discord's channel ids; nothing for a
/// DM or a Matrix room, which no server holds.
pub(super) fn room_server(room: &str) -> Option<String> {
    icebreak_model::ids::parse_room(room)
        .map(|(server, _)| server.to_owned())
        .filter(|server| server != icebreak_model::ids::DM_GUILD)
}

/// A room as a plugin sees it: what the sidebar shows of it, and the server it
/// belongs to, which is how a plugin tells a channel from a conversation.
pub fn room_view(
    room: &ChatRoom,
    account: Option<&str>,
    folded: &std::collections::BTreeSet<String>,
) -> RoomView {
    RoomView {
        id: room.id.clone(),
        name: room.name.clone(),
        network: match room.network {
            icebreak_model::network::Network::Discord => {
                icebreak_plugin_api::event::Network::Discord
            }
            icebreak_model::network::Network::Matrix => icebreak_plugin_api::event::Network::Matrix,
        },
        server: room_server(&room.id),
        dm: room.direct,
        group: is_group(room),
        nsfw: room.mark.age_restricted,
        category: false,
        category_id: room.category_id.as_deref().map(str::to_owned),
        category_name: room
            .category_id
            .is_some()
            .then(|| room.category.clone())
            .filter(|name| !name.is_empty()),
        voice: voice_people(room, account),
        unread: room.unread,
        mentions: room.mentions,
        muted: room.muted,
        kind: room_kind(room).to_owned(),
        parent: room.parent.clone(),
        user_limit: room.voice_limit.map(std::num::NonZeroU8::get),
        locked: room.locked || room.join_locked,
        read_only: room.read_only,
        members: room.recipients.clone(),
        collapsed: false,
        category_collapsed: room
            .category_id
            .as_deref()
            .is_some_and(|category| folded.contains(category)),
    }
}

/// What kind of room it is, as the sidebar's icon says.
pub fn room_kind(room: &ChatRoom) -> &'static str {
    use icebreak_model::chat::MarkKind;
    if room.direct {
        return if is_group(room) { "group" } else { "dm" };
    }
    if room.parent.is_some() {
        return "thread";
    }
    if room.forum {
        return if room.mark.kind == MarkKind::Media {
            "media"
        } else {
            "forum"
        };
    }
    match room.mark.kind {
        MarkKind::Stage => "stage",
        MarkKind::Announcement => "announcement",
        MarkKind::Rules => "rules",
        MarkKind::Media => "media",
        MarkKind::Plain if room.voice => "voice",
        MarkKind::Plain => "text",
    }
}

/// A DM with several people: a Discord group DM, which has no one other
/// person, or a Matrix room marked direct with more than two members.
pub fn is_group(room: &ChatRoom) -> bool {
    room.direct && room.person.is_none()
}

/// A Discord category as `rooms.get` answers it, from a channel listed
/// under it: its id and name, its server, and that it is one.
pub(super) fn category_view(id: &str, under: &RoomView) -> RoomView {
    RoomView {
        id: id.to_owned(),
        name: under.category_name.clone().unwrap_or_default(),
        network: under.network,
        server: under.server.clone(),
        dm: false,
        group: false,
        nsfw: false,
        category: true,
        category_id: None,
        category_name: None,
        voice: Vec::new(),
        unread: 0,
        mentions: 0,
        muted: false,
        kind: "category".to_owned(),
        parent: None,
        user_limit: None,
        locked: false,
        read_only: false,
        members: Vec::new(),
        collapsed: under.category_collapsed,
        category_collapsed: false,
    }
}

/// Who is in a voice channel or a DM's call, as the sidebar lists them.
pub fn voice_people(
    room: &ChatRoom,
    account: Option<&str>,
) -> Vec<icebreak_plugin_api::call::VoicePerson> {
    room.people
        .iter()
        .take(icebreak_plugin_api::call::VoiceView::MAX_PEOPLE)
        .map(|person| icebreak_plugin_api::call::VoicePerson {
            id: person.id.clone(),
            name: person.name.clone(),
            own: person.elsewhere || account == Some(person.id.as_str()),
            muted: person.muted,
            deafened: person.deafened,
            server_muted: person.server_muted || person.server_deafened,
            speaking: false,
            streaming: person.streaming,
            video: person.video,
        })
        .collect()
}

/// A member as a plugin sees them.
pub(super) fn person(member: &ChatMember) -> PersonView {
    PersonView {
        id: member.id.clone(),
        name: member.name.clone(),
        display_name: member.username.clone(),
        own: false,
        bot: member.bot,
        avatar: web_avatar(member.avatar.as_deref()),
    }
}

/// A message of the open room as a plugin sees it.
///
/// The body is the text the timeline shows, and its files are listed with the
/// address `media.get` reads them by: a plugin gets no token, and the address
/// is the one the message carries.
pub(super) fn message_view(message: &ChatMessage, room: &str) -> MessageView {
    // A Discord message by its own id, `d:<id>`, as live events, decorations
    // and menus name it: the row id of a message this client sent this
    // session is its nonce (`n:<nonce>`), which names nothing on Discord.
    let id = if icebreak_model::ids::parse_room(room).is_some() && message.item.starts_with("d:") {
        message.item.clone()
    } else {
        message.id.clone()
    };
    MessageView {
        room: room.to_owned(),
        author: PersonView {
            // The person as every surface names them: the bare snowflake.
            id: icebreak_model::ids::sender_user(&message.sender)
                .unwrap_or(&message.sender)
                .to_owned(),
            name: message.author.clone(),
            display_name: None,
            own: message.own,
            bot: message.bot,
            avatar: web_avatar(message.avatar.as_deref()),
        },
        body: message.body.clone(),
        body_raw: raw_body(message, room),
        at: message.timestamp * 1000,
        edited: message.edited,
        deleted: message.deleted,
        attachments: message
            .attachments
            .iter()
            .enumerate()
            .map(|(index, file)| icebreak_plugin_api::event::AttachmentView {
                id: format!("{id}:{index}"),
                name: file.name.clone(),
                bytes: file.size.unwrap_or_default(),
                media: file.url.as_deref().unwrap_or_default().to_owned(),
                content_type: icebreak_plugin_types::content_type(&file.name),
            })
            .collect(),
        reply_to: message.reply.as_ref().and_then(|reply| reply.item.clone()),
        mentions_me: message.mentions_me,
        pinned: message.pinned,
        webhook: message.webhook,
        stickers: chat_stickers(message),
        flags: message.flags,
        embeds: message
            .embeds
            .iter()
            .map(|embed| icebreak_plugin_api::event::EmbedView {
                url: embed.url.clone(),
                title: embed.title.clone(),
                description: embed.description.clone(),
                provider: embed.provider.clone(),
                author: embed.author.clone(),
                footer: embed.footer.clone(),
                colour: embed.color,
                video: embed.video,
                ..Default::default()
            })
            .collect(),
        id,
    }
}

/// A timeline message's body as Discord holds it: each mention the timeline
/// shows by name (`@Bob`, `@Mods`, `#general`) put back as `<@id>`,
/// `<@&role>` or `<#channel>`, where the body says that name at the places
/// its mention notes, and each custom emoji it shows as `:name:` as
/// `<:name:id>` or `<a:name:id>`. `@everyone` and `@here` read the same
/// either way, and a Matrix room's body is what it is. A `<t:…>` time is the
/// date the timeline shows: Icebreak keeps no other. A picture's link that is
/// all the text there is, which the timeline leaves out, is the body.
pub fn raw_body(message: &ChatMessage, room: &str) -> String {
    use icebreak_text::mention::Target;
    if message.body.is_empty() && !message.left_out.is_empty() {
        return message.left_out.clone();
    }
    if icebreak_model::ids::parse_room(room).is_none()
        || (message.mentions.is_empty() && message.emoji.is_empty())
    {
        return message.body.clone();
    }
    let mut spans: Vec<(usize, usize, String)> = Vec::new();
    // The message's own emoji come first in its list, then those of its
    // reactions: the first of a name is the one its text shows.
    let mut named: Vec<&str> = Vec::new();
    for emoji in &message.emoji {
        if emoji.text.len() < 3 || named.contains(&emoji.text.as_str()) {
            continue;
        }
        named.push(&emoji.text);
        let name = emoji.text.trim_matches(':');
        let token = if emoji.animated {
            format!("<a:{name}:{}>", emoji.id)
        } else {
            format!("<:{name}:{}>", emoji.id)
        };
        for (at, text) in message.body.match_indices(emoji.text.as_str()) {
            spans.push((at, at + text.len(), token.clone()));
        }
    }
    for mention in &message.mentions {
        let token = match &mention.target {
            Target::User(id) => format!("<@{id}>"),
            Target::Role(id) => format!("<@&{id}>"),
            Target::Channel(room) => match icebreak_model::ids::parse_room(room) {
                Some((_, channel)) => format!("<#{channel}>"),
                None => continue,
            },
            Target::Everyone => continue,
        };
        for &at in &mention.at {
            let end = at + mention.text.len();
            if message.body.get(at..end) == Some(mention.text.as_str()) {
                spans.push((at, end, token.clone()));
            }
        }
    }
    spans.sort_by_key(|(at, ..)| *at);
    let mut raw = String::with_capacity(message.body.len());
    let mut from = 0;
    for (at, end, token) in spans {
        if at < from {
            continue;
        }
        raw.push_str(&message.body[from..at]);
        raw.push_str(&token);
        from = end;
    }
    raw.push_str(&message.body[from..]);
    raw
}

/// The stickers a message of the timeline carries, by the id their picture's
/// address names.
pub fn chat_stickers(message: &ChatMessage) -> Vec<icebreak_plugin_api::event::StickerView> {
    message
        .attachments
        .iter()
        .filter(|file| file.placement == icebreak_model::chat::Placement::Sticker)
        .filter_map(|file| {
            let id = icebreak_plugin_api::event::StickerView::id_of(file.url.as_deref()?)?;
            Some(icebreak_plugin_api::event::StickerView {
                id: id.to_owned(),
                name: file.name.clone(),
            })
        })
        .collect()
}

/// The system's time zone by its IANA name: `TZ`, else what `/etc/localtime`
/// links to, as every program on a Unix reads it.
pub(super) fn system_time_zone() -> Option<String> {
    if let Ok(zone) = std::env::var("TZ") {
        let zone = zone.trim_start_matches(':');
        if !zone.is_empty() && !zone.starts_with('/') {
            return Some(zone.to_owned());
        }
    }
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let target = target.to_str()?;
    let (_, zone) = target.split_once("zoneinfo/")?;
    (!zone.is_empty()).then(|| zone.to_owned())
}

/// The person's language, from the environment: `LC_ALL` first, then `LANG`,
/// as every program on a Unix reads them, and `en-GB` when neither says.
pub(super) fn system_locale() -> String {
    for name in ["LC_ALL", "LANG"] {
        let Ok(value) = std::env::var(name) else {
            continue;
        };
        let tag = language_tag(&value);
        if !tag.is_empty() {
            return tag;
        }
    }
    "en-GB".to_owned()
}

/// `en_GB.UTF-8` as a language tag, `en-GB`: what a POSIX locale looks like as
/// the tag every other program uses.
pub(super) fn language_tag(locale: &str) -> String {
    let locale = locale.split('.').next().unwrap_or_default();
    let locale = locale.split('@').next().unwrap_or_default();
    if locale.is_empty() || locale == "C" || locale == "POSIX" {
        return String::new();
    }
    let mut parts = locale.split('_');
    let language = parts.next().unwrap_or_default().to_ascii_lowercase();
    let country = parts.next().map(str::to_ascii_uppercase);
    match country {
        Some(country) if !country.is_empty() => format!("{language}-{country}"),
        _ => language,
    }
}
