use super::*;

/// A message, or a page of them, of a Discord conversation the window doesn't
/// hold, as the plugin is told them: `messages.get` and `messages.history`
/// for any channel the account can read, asked of Discord as its client asks.
pub(super) async fn messages(
    discord: &Discord,
    room: &str,
    message: Option<String>,
    (before, after): (Option<String>, Option<String>),
    limit: Option<usize>,
) -> HostReturn {
    use icebreak_discord_api::api::Span;
    let Some((guild, channel)) = discord::parse_room(room) else {
        return HostReturn::Error {
            message: format!("{room} isn't a Discord conversation"),
        };
    };
    // Both forms of a message's id are read: the timeline's `d:<id>` and the
    // bare Discord one.
    let bare = |id: &str| id.strip_prefix("d:").unwrap_or(id).to_owned();
    match message {
        Some(id) => {
            let id = bare(&id);
            match discord.history(guild, channel, Span::Around(&id)).await {
                Ok(page) => match page.messages.iter().find(|message| message.id == id) {
                    Some(found) => listed(super::plugin_view::message_view(discord, room, found).0),
                    None => HostReturn::Ok(serde_json::Value::Null),
                },
                Err(error) => failed(&error),
            }
        }
        None => {
            let before = before.map(|id| bare(&id));
            let after = after.map(|id| bare(&id));
            let span = match (&before, &after) {
                (Some(id), _) => Span::Before(id),
                (None, Some(id)) => Span::After(id),
                (None, None) => Span::Latest,
            };
            match discord.history(guild, channel, span).await {
                Ok(page) => {
                    let limit = limit.unwrap_or(50).clamp(1, 100);
                    // Oldest first: a page before a message, or the newest,
                    // keeps its newest; a page after one keeps its oldest.
                    let skip = if after.is_some() && before.is_none() {
                        0
                    } else {
                        page.messages.len().saturating_sub(limit)
                    };
                    let views: Vec<_> = page
                        .messages
                        .iter()
                        .skip(skip)
                        .take(limit)
                        .map(|message| super::plugin_view::message_view(discord, room, message).0)
                        .collect();
                    listed(views)
                }
                Err(error) => failed(&error),
            }
        }
    }
}

/// A recording sent as a voice message, as Discord's clients send one: the
/// Ogg Opus uploaded, then a message with only it, flagged a voice message,
/// with its length and waveform.
pub(super) async fn voice(
    discord: &Discord,
    room: &str,
    path: &std::path::Path,
    duration_ms: u64,
    waveform: &str,
) -> HostReturn {
    let Some((guild, channel)) = discord::parse_room(room) else {
        return HostReturn::Error {
            message: format!("{room} isn't a Discord conversation"),
        };
    };
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(error) => {
            return HostReturn::Error {
                message: format!("the recording can't be read: {error}"),
            };
        }
    };
    use base64::Engine as _;
    let waveform = match base64::engine::general_purpose::STANDARD.decode(waveform) {
        Ok(bytes) => bytes,
        Err(_) => {
            return HostReturn::Error {
                message: "Invalid recording waveform".into(),
            };
        }
    };
    let nonce = icebreak_discord_proto::message::nonce();
    let options = icebreak_discord_api::api::Sending {
        nonce: &nonce,
        reply: None,
        ping_reply: false,
        silent: false,
    };
    match discord
        .send_voice_message(
            guild,
            channel,
            bytes,
            duration_ms as f32 / 1000.0,
            &waveform,
            options,
        )
        .await
    {
        Ok(_) => HostReturn::Ok(serde_json::Value::Bool(true)),
        Err(error) => failed(&error),
    }
}

/// Discord's affinity scores, read-only, as a plugin is told them: people by
/// their user id, highest first, and servers as `rooms.list` names them.
pub(super) async fn affinities(
    discord: &Discord,
    request: icebreak_plugin_api::account::AffinitiesRequest,
) -> HostReturn {
    use icebreak_plugin_api::account::AffinityOf;
    let which = match (request.of, request.detailed) {
        (AffinityOf::Servers, _) => icebreak_discord_api::service::Affinities::Servers,
        (AffinityOf::Users, false) => icebreak_discord_api::service::Affinities::Users,
        (AffinityOf::Users, true) => icebreak_discord_api::service::Affinities::UsersDetailed,
    };
    match discord.affinities(which).await {
        Ok(answer) => listed(affinities_of(&answer)),
        Err(error) => failed(&error),
    }
}

/// The three answers Discord gives (docs.discord.food, resources/user,
/// User Affinity Object and its v2), read into one shape.
pub(super) fn affinities_of(
    answer: &serde_json::Value,
) -> icebreak_plugin_api::account::Affinities {
    use icebreak_plugin_api::account::{Affinities, ServerAffinity, UserAffinity};
    let float = |value: &serde_json::Value| value.as_f64();
    let rank = |value: &serde_json::Value| value.as_u64().and_then(|n| u32::try_from(n).ok());
    let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
    let mut users: Vec<UserAffinity> = answer["user_affinities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            // v1 names the person `user_id`, v2 `other_user_id`.
            if let Some(person) = entry["user_id"].as_str() {
                return Some(UserAffinity {
                    person: person.to_owned(),
                    affinity: float(&entry["affinity"]).unwrap_or_default(),
                    ..UserAffinity::default()
                });
            }
            let person = entry["other_user_id"].as_str()?.to_owned();
            let communication = float(&entry["communication_probability"]);
            Some(UserAffinity {
                person,
                affinity: communication.unwrap_or_default(),
                is_friend: entry["is_friend"].as_bool(),
                user_segment: text(&entry["user_segment"]),
                other_user_segment: text(&entry["other_user_segment"]),
                dm_probability: float(&entry["dm_probability"]),
                dm_rank: rank(&entry["dm_rank"]),
                vc_probability: float(&entry["vc_probability"]),
                vc_rank: rank(&entry["vc_rank"]),
                server_message_probability: float(&entry["server_message_probability"]),
                server_message_rank: rank(&entry["server_message_rank"]),
                communication_probability: communication,
                communication_rank: rank(&entry["communication_rank"]),
            })
        })
        .collect();
    users.sort_by(|a, b| b.affinity.total_cmp(&a.affinity));
    let mut servers: Vec<ServerAffinity> = answer["guild_affinities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            Some(ServerAffinity {
                server: crate::discord::server_id(entry["guild_id"].as_str()?),
                affinity: float(&entry["affinity"]).unwrap_or_default(),
            })
        })
        .collect();
    servers.sort_by(|a, b| b.affinity.total_cmp(&a.affinity));
    Affinities { users, servers }
}

/// One page of a search, as the search box asks Discord for it, newest first.
pub(super) async fn search(
    discord: &Discord,
    request: icebreak_plugin_api::account::SearchRequest,
) -> HostReturn {
    // A server by the bare guild every surface sends, or as `discord:<guild>`.
    let scope = discord::parse_room(&request.place)
        .map(|(guild, channel)| (guild.to_owned(), Some(channel.to_owned())))
        .or_else(|| discord::parse_server(&request.place).map(|guild| (guild.to_owned(), None)))
        .or_else(|| {
            icebreak_plugin_api::shapes::snowflake(&request.place)
                .then(|| (request.place.clone(), None))
        });
    let Some((guild, channel)) = scope else {
        return HostReturn::Error {
            message: format!(
                "{} isn't a Discord conversation or server to search",
                request.place
            ),
        };
    };
    let searched = discord
        .search(
            &guild,
            channel.as_deref(),
            &request.query,
            icebreak_discord_proto::search::Sort::Newest,
            request.offset,
            &|| {},
        )
        .await;
    match searched {
        Ok(icebreak_discord_api::service::Searched::Found(page)) => {
            let hits = hits_in(discord, &guild, &page.messages, &page.threads)
                .into_iter()
                .take(icebreak_plugin_api::account::SEARCH_PAGE)
                .map(|hit| SearchHit {
                    room: hit.room,
                    message: hit.message.id,
                    author: hit.message.sender,
                    body: hit.message.body,
                    at: hit.message.timestamp,
                })
                .collect();
            listed(SearchPage {
                total: page.total,
                hits,
                indexing: page.indexing_older,
            })
        }
        Ok(icebreak_discord_api::service::Searched::Indexing) => listed(SearchPage {
            indexing: true,
            ..SearchPage::default()
        }),
        Err(error) => failed(&error),
    }
}

/// What the account may do in a server, as `servers.list` and
/// `servers.details` give it: its roles' permissions as a decimal string, none
/// while nobody is signed in.
pub(super) fn own_permissions(
    held: &icebreak_discord_proto::marked::MarkedServer,
    me: Option<&str>,
) -> String {
    me.map_or(0, |me| held.server_permissions(me, &held.marks.roles))
        .to_string()
}

/// `servers.details`' answer for a server the account is in.
pub(super) fn server_details(
    server: &icebreak_discord_proto::ready::Server,
    permissions: String,
) -> icebreak_plugin_api::call::ServerDetailsView {
    use icebreak_plugin_api::call::{
        RoleView, ServerDetailsView, ServerEmojiView, ServerStickerView,
    };
    let mut roles: Vec<RoleView> = server
        .role_names
        .iter()
        .filter(|(id, _)| **id != server.id)
        .map(|(id, name)| RoleView {
            id: id.clone(),
            name: name.clone(),
            colour: server.role_colors.get(id).map(|(_, colour)| *colour),
            icon: server.role_icons.get(id).map(|icon| icon.to_string()),
            position: server.role_positions.get(id).copied().unwrap_or_default(),
            permissions: server
                .roles
                .get(id)
                .copied()
                .unwrap_or_default()
                .to_string(),
            mentionable: server.mentionable_roles.contains(id),
            managed: server.managed_roles.contains(id),
        })
        .collect();
    roles.sort_by(|a, b| b.position.cmp(&a.position).then_with(|| a.id.cmp(&b.id)));
    ServerDetailsView {
        permissions,
        roles,
        emojis: server
            .emojis
            .iter()
            .map(|emoji| ServerEmojiView {
                id: emoji.id.clone(),
                name: emoji.name.clone(),
                animated: emoji.animated,
                url: format!(
                    "https://cdn.discordapp.com/emojis/{}.webp{}",
                    emoji.id,
                    if emoji.animated { "?animated=true" } else { "" }
                ),
                available: emoji.available,
            })
            .collect(),
        stickers: server
            .stickers
            .iter()
            .map(|sticker| ServerStickerView {
                id: sticker.id.clone(),
                name: sticker.name.clone(),
                format: sticker.format,
                url: format!(
                    "https://media.discordapp.net/stickers/{}.{}",
                    sticker.id,
                    match sticker.format {
                        3 => "json",
                        4 => "gif",
                        _ => "png",
                    }
                ),
            })
            .collect(),
        about: super::plugin_more::server_about(server),
    }
}

/// `people.profile`'s answer from a fetched profile.
pub(super) fn profile_view(
    profile: &icebreak_discord_proto::profile::Profile,
    role_names: Vec<String>,
    friend_since_ms: Option<u64>,
    activities: &icebreak_model::chat::Activities,
) -> icebreak_plugin_api::call::ProfileView {
    use icebreak_plugin_api::call::{
        ActivityView, ConnectionView, MutualServerView, ProfileView, RelationView,
    };
    let text = |value: &Option<Box<str>>| value.as_deref().map(str::to_owned);
    ProfileView {
        id: profile.user_id.clone(),
        name: profile.name.clone(),
        username: profile.username.clone(),
        pronouns: profile.pronouns.clone().filter(|words| !words.is_empty()),
        bio: profile.bio.clone().filter(|words| !words.is_empty()),
        banner: profile.banner.clone(),
        accent: profile.accent,
        theme_colours: profile.theme,
        created_ms: profile.created,
        joined_ms: profile.joined,
        friend_since_ms,
        role_names,
        mutual_servers: profile
            .mutual_servers
            .iter()
            .map(|server| MutualServerView {
                id: server.id.clone(),
                nick: server.nick.clone(),
            })
            .collect(),
        mutual_friends: profile
            .mutual_friends
            .iter()
            .map(|friend| RelationView {
                id: friend.id.clone(),
                name: friend.name.clone(),
                username: None,
                avatar: friend.avatar.clone(),
                since: None,
            })
            .collect(),
        connections: profile
            .connections
            .iter()
            .map(|connection| ConnectionView {
                kind: connection.kind.clone(),
                name: connection.name.clone(),
                verified: connection.verified,
                url: connection.url.clone(),
            })
            .collect(),
        activities: activities
            .iter()
            .map(|activity| ActivityView {
                kind: format!("{:?}", activity.kind).to_ascii_lowercase(),
                name: activity.name.to_string(),
                details: text(&activity.details),
                state: text(&activity.state),
                start_ms: activity.start,
                end_ms: activity.end,
                url: text(&activity.url),
                link: text(&activity.link),
                large_image: text(&activity.large_image),
                application_id: text(&activity.application_id),
            })
            .collect(),
    }
}
