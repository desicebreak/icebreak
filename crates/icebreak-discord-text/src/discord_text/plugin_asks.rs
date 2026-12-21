//! What a plugin asks of the Discord account that Discord or Spotify answers:
//! its own activity, the bio and pronouns, a search, the signed-in devices,
//! and the linked Spotify's player. Each runs on a task of its own and its
//! answer comes back as [`Event::PluginAnswered`] under the plugin's call, so
//! nothing waits on the network but the plugin that asked.

use super::{commands::NOT_DISCORD, render::hits_in, *};
use icebreak_plugin_api::account::{
    ActivitySet, SearchHit, SearchPage, SessionView, SpotifyAction,
};
use icebreak_plugin_api::call::HostReturn;
use icebreak_protocol::chat::PluginAsk;

mod answers;
mod queries;

pub(crate) use answers::gateway_activity;
pub(super) use answers::{failed, listed};
use answers::{sessions_of, spotify_command};
use queries::{affinities, messages, own_permissions, profile_view, search, server_details, voice};

/// Carries out a plugin's ask, or gives back any other command.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    if let Command::Discord(DiscordCommand::PluginPresence { id, activities }) = command {
        super::plugin_more::presence_answered(id, activities);
        return None;
    }
    let Command::Discord(DiscordCommand::PluginAsk {
        plugin,
        call,
        mut ask,
    }) = command
    else {
        return Some(command);
    };
    // Call zero is teardown. It must leave the next plugin's work alone.
    if call == 0 && matches!(*ask, PluginAsk::Activity(None)) {
        if let Ok(discord) = discord {
            discord.remove_plugin_activity(&plugin);
        }
        return None;
    }
    let change = match (&discord, &mut *ask) {
        (Ok(discord), PluginAsk::Activity(activity)) => Some(discord.set_plugin_activity(
            &plugin,
            activity.take().map(|activity| gateway_activity(*activity)),
        )),
        _ => None,
    };
    let answered = {
        let events = events.clone();
        move |answer: HostReturn| {
            let _ = events.send(Event::PluginAnswered {
                plugin,
                call,
                answer,
            });
        }
    };
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            answered(HostReturn::Error {
                message: if why.is_empty() { NOT_DISCORD } else { why }.to_owned(),
            });
            return None;
        }
    };
    tokio::spawn(async move {
        let answer = match *ask {
            PluginAsk::Activity(_) => match change.expect("reserved before spawning").await {
                Ok(()) => HostReturn::Ok(serde_json::Value::Bool(true)),
                Err(error) => failed(&error),
            },
            PluginAsk::Profile { bio, pronouns } => {
                match discord
                    .set_bio_and_pronouns(bio.as_deref(), pronouns.as_deref())
                    .await
                {
                    Ok(()) => HostReturn::Ok(serde_json::Value::Bool(true)),
                    Err(error) => failed(&error),
                }
            }
            PluginAsk::Search(request) => search(&discord, request).await,
            PluginAsk::Sessions => match discord.auth_sessions().await {
                Ok(answer) => listed(sessions_of(&answer)),
                Err(error) => failed(&error),
            },
            PluginAsk::Affinities(request) => affinities(&discord, request).await,
            PluginAsk::Messages {
                room,
                message,
                before,
                after,
                limit,
            } => messages(&discord, &room, message, (before, after), limit).await,
            PluginAsk::ServerDetails { server } => {
                let guild = discord::parse_server(&server).unwrap_or(&server).to_owned();
                let snapshot = discord.snapshots().borrow().clone();
                match snapshot.servers.iter().find(|held| held.id == guild) {
                    Some(held) => listed(server_details(
                        held,
                        own_permissions(held, snapshot.user_id.as_deref()),
                    )),
                    None => HostReturn::Error {
                        message: format!("the account isn't in a server `{server}`"),
                    },
                }
            }
            PluginAsk::PersonProfile {
                person,
                server,
                activities,
            } => {
                let guild = server
                    .as_deref()
                    .map(|server| discord::parse_server(server).unwrap_or(server).to_owned())
                    .unwrap_or_else(|| icebreak_discord_proto::ready::PRIVATE.to_owned());
                let person = person
                    .strip_prefix("discord:")
                    .unwrap_or(&person)
                    .to_owned();
                match discord.profile(&guild, &person, |_| {}).await {
                    Ok(profile) => {
                        let snapshot = discord.snapshots().borrow().clone();
                        let role_names = snapshot
                            .servers
                            .iter()
                            .find(|held| held.server.id == guild)
                            .map(|held| {
                                held.server
                                    .named_roles(&profile.roles)
                                    .into_iter()
                                    .map(|(name, _)| name)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let friend_since_ms = snapshot
                            .friend_list
                            .iter()
                            .find(|friend| friend.user_id == person)
                            .and_then(|friend| friend.since);
                        listed(profile_view(
                            &profile,
                            role_names,
                            friend_since_ms,
                            &activities,
                        ))
                    }
                    Err(error) => failed(&error),
                }
            }
            PluginAsk::Servers => {
                let snapshot = discord.snapshots().borrow().clone();
                let now = icebreak_text::clock::now_ms();
                listed(
                    snapshot
                        .servers
                        .iter()
                        .map(|held| {
                            let notifications = &held.marks.notifications;
                            // What its rail icon would count unmuted: every
                            // channel this account may read, threads too.
                            let (unread, mentions) = held
                                .channels()
                                .filter(|channel| {
                                    channel.marks.access
                                        != icebreak_discord_proto::ready::Access::Hidden
                                })
                                .fold((0u64, 0u64), |(unread, mentions), channel| {
                                    (
                                        unread + u64::from(channel.marks.unread),
                                        mentions + channel.marks.mentions,
                                    )
                                });
                            icebreak_plugin_api::call::ServerView {
                                unread,
                                mentions,
                                id: held.server.id.clone(),
                                name: held.server.name.clone(),
                                icon: held.server.icon.as_ref().map(|icon| {
                                    if icon.starts_with("https://") {
                                        icon.clone()
                                    } else {
                                        format!(
                                            "https://cdn.discordapp.com/icons/{}/{icon}.png",
                                            held.server.id
                                        )
                                    }
                                }),
                                muted: held.marks.muted,
                                permissions: own_permissions(held, snapshot.user_id.as_deref()),
                                muted_channels: notifications
                                    .overrides
                                    .keys()
                                    .filter(|channel| notifications.channel_muted(channel, now))
                                    .cloned()
                                    .collect(),
                            }
                        })
                        .collect::<Vec<_>>(),
                )
            }
            PluginAsk::Relations { blocked } => {
                let snapshot = discord.snapshots().borrow().clone();
                let people: Vec<icebreak_plugin_api::call::RelationView> = if blocked {
                    snapshot
                        .blocked_list
                        .iter()
                        .map(|person| icebreak_plugin_api::call::RelationView {
                            id: person.user_id.clone(),
                            name: person.name.clone(),
                            username: person.username.clone(),
                            avatar: person.avatar.clone(),
                            since: None,
                        })
                        .collect()
                } else {
                    snapshot
                        .friend_list
                        .iter()
                        .map(|person| icebreak_plugin_api::call::RelationView {
                            id: person.user_id.clone(),
                            name: person.name.clone(),
                            username: None,
                            avatar: person.avatar.clone(),
                            since: person.since,
                        })
                        .collect()
                };
                listed(people)
            }
            PluginAsk::FavouriteGifs => match discord.favorite_gifs().await {
                Ok(mut favourites) => {
                    favourites.sort_by_key(|favourite| favourite.order);
                    listed(
                        favourites
                            .into_iter()
                            .map(|favourite| {
                                serde_json::json!({
                                    "url": favourite.url,
                                    "src": favourite.src,
                                    "video": favourite.video,
                                    "width": favourite.width,
                                    "height": favourite.height,
                                })
                            })
                            .collect::<Vec<_>>(),
                    )
                }
                Err(error) => failed(&error),
            },
            PluginAsk::Media { url } => {
                let limit = icebreak_plugin_types::MEDIA_MAX_BYTES as usize;
                match discord.download_now(&url, limit + 1).await {
                    Ok(bytes) if bytes.len() > limit => HostReturn::Denied {
                        reason: format!(
                            "`{url}` is over {limit} bytes, and one answer carries at most that"
                        ),
                    },
                    Ok(bytes) => HostReturn::Ok(serde_json::json!({
                        "bytes": bytes.len(),
                        "bytes_base64": icebreak_plugin_api::call::base64::encode(&bytes),
                    })),
                    Err(error) => failed(&error),
                }
            }
            PluginAsk::Moderate(asked) => {
                let (guild, user, reason) = (&asked.server, &asked.person, &asked.reason);
                let done = match asked.action.as_str() {
                    "timeout" => {
                        let minutes = asked.minutes.unwrap_or(1);
                        let until = icebreak_text::clock::now_ms() + minutes * 60_000;
                        discord.time_out(guild, user, Some(until), reason).await
                    }
                    "end_timeout" => discord.time_out(guild, user, None, reason).await,
                    "kick" => discord.kick(guild, user, reason).await,
                    "ban" => {
                        discord
                            .ban(guild, user, asked.delete_seconds.unwrap_or(0), reason)
                            .await
                    }
                    "unban" => discord.unban(guild, user).await,
                    "add_role" => {
                        discord
                            .add_role_members(
                                guild,
                                asked.role.as_deref().unwrap_or_default(),
                                std::slice::from_ref(user),
                            )
                            .await
                    }
                    "remove_role" => {
                        discord
                            .remove_role_member(
                                guild,
                                asked.role.as_deref().unwrap_or_default(),
                                user,
                            )
                            .await
                    }
                    "mute" | "unmute" => {
                        discord
                            .server_mute(guild, user, asked.action == "mute")
                            .await
                    }
                    "deafen" | "undeafen" => {
                        discord
                            .server_deafen(guild, user, asked.action == "deafen")
                            .await
                    }
                    "move" => {
                        discord
                            .move_member(guild, user, asked.channel.as_deref())
                            .await
                    }
                    "disconnect" => discord.move_member(guild, user, None).await,
                    other => Err(anyhow::anyhow!("discord.moderate doesn't {other}")),
                };
                match done {
                    Ok(()) => HostReturn::Ok(serde_json::Value::Bool(true)),
                    Err(error) => failed(&error),
                }
            }
            PluginAsk::Arrange(entries) => {
                let folders: Vec<icebreak_discord_proto::settings::Folder> = entries
                    .into_iter()
                    .map(|entry| icebreak_discord_proto::settings::Folder {
                        id: entry.folder,
                        name: entry.name,
                        color: entry.color,
                        servers: entry.servers,
                    })
                    .collect();
                match discord.arrange_servers(&folders).await {
                    Ok(()) => HostReturn::Ok(serde_json::Value::Bool(true)),
                    Err(error) => failed(&error),
                }
            }
            PluginAsk::Invite { code } => match discord.invite(&code, None).await {
                Ok(preview) => {
                    let member = discord
                        .snapshots()
                        .borrow()
                        .servers
                        .iter()
                        .any(|held| held.id == preview.guild);
                    listed(icebreak_plugin_api::call::InviteView {
                        code: preview.code.clone(),
                        server: discord::server_id(&preview.guild),
                        name: preview.name.clone(),
                        icon: preview.icon.clone(),
                        room: discord::room_id(&preview.guild, &preview.channel),
                        channel: preview.channel_name.clone(),
                        voice: preview.voice(),
                        members: preview.members,
                        online: preview.online,
                        member,
                    })
                }
                Err(error) => failed(&error),
            },
            PluginAsk::Badges { person, server } => {
                // A server id as `rooms.list` names it, or a bare one.
                let guild = server
                    .as_deref()
                    .map(|server| discord::parse_server(server).unwrap_or(server).to_owned())
                    .unwrap_or_else(|| icebreak_discord_proto::ready::PRIVATE.to_owned());
                let person = person
                    .strip_prefix("discord:")
                    .unwrap_or(&person)
                    .to_owned();
                match discord.profile(&guild, &person, |_| {}).await {
                    Ok(profile) => listed(
                        profile
                            .badges
                            .iter()
                            .map(|badge| icebreak_plugin_api::call::BadgeView {
                                id: badge.id.clone(),
                                description: badge.description.clone(),
                                icon: badge.icon.clone(),
                                link: badge.link.clone(),
                            })
                            .collect::<Vec<_>>(),
                    ),
                    Err(error) => failed(&error),
                }
            }
            PluginAsk::Voice {
                room,
                path,
                duration_ms,
                waveform,
            } => voice(&discord, &room, &path, duration_ms, &waveform).await,
            PluginAsk::More(call) => super::plugin_more::run(&discord, call).await,
            PluginAsk::Spotify(action) => match discord.spotify(spotify_command(action)).await {
                Ok(value) => HostReturn::Ok(value),
                Err(refusal) => HostReturn::Error {
                    message: refusal.to_string(),
                },
            },
        };
        answered(answer);
    });
    None
}

#[cfg(test)]
mod tests;
