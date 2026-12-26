use super::*;

/// Whether a member's change comes from a dialog, which waits for how it
/// went; a role, the end of a timeout, or a change to their voice is
/// chosen from the menu.
pub(super) fn from_dialog(change: &MemberChange) -> bool {
    !matches!(
        change,
        MemberChange::Role { .. }
            | MemberChange::Timeout { until_ms: None, .. }
            | MemberChange::ServerMute(_)
            | MemberChange::ServerDeafen(_)
            | MemberChange::Move(_)
    )
}

/// Carries out a choice from a Discord server's, category's or channel's
/// menu that makes, reads, changes or deletes a channel, and says how it went.
/// Leaves a Discord server or group DM, answering with [`ServerEvent::Left`].
pub(super) fn leave(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) {
    let (place, target) = match command {
        Command::Server(ServerCommand::LeaveServer { server }) => {
            let guild = discord::parse_server(&server).map(str::to_owned);
            (server, guild.map(|guild| (guild, None)))
        }
        Command::People(PeopleCommand::LeaveGroup { room, silent }) => {
            let channel = discord::parse_room(&room)
                .filter(|(guild, _)| *guild == discord::DM_GUILD)
                .map(|(_, channel)| channel.to_owned());
            (room, channel.map(|channel| (channel, Some(silent))))
        }
        _ => return,
    };
    let (discord, (id, silent)) = match (discord, target) {
        (Ok(discord), Some(target)) => (discord.clone(), target),
        (discord, _) => {
            let _ = events.send(Event::Server(ServerEvent::Left {
                place,
                result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
            }));
            return;
        }
    };
    let events = events.clone();
    tokio::spawn(async move {
        let (result, what) = match silent {
            None => (discord.leave_server(&id).await, "server"),
            Some(silent) => (discord.leave_group(&id, silent).await, "group"),
        };
        let result = result.map_err(|error| {
            tracing::warn!(error = format!("{error:#}"), what, "could not leave");
            format!("Couldn't leave the {what}: {error}")
        });
        let _ = events.send(Event::Server(ServerEvent::Left { place, result }));
    });
}

/// Saves a Discord server's privacy settings, answering with
/// [`ServerEvent::ServerPrivacySaved`].
pub(super) fn set_server_privacy(
    server: String,
    privacy: icebreak_model::chat::ServerPrivacy,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) {
    let guild = discord::parse_server(&server).map(str::to_owned);
    let (discord, guild) = match (discord, guild) {
        (Ok(discord), Some(guild)) => (discord.clone(), guild),
        (discord, _) => {
            let _ = events.send(Event::Server(ServerEvent::ServerPrivacySaved {
                server,
                result: Err(discord.err().unwrap_or(NOT_DISCORD).into()),
            }));
            return;
        }
    };
    let events = events.clone();
    tokio::spawn(async move {
        let settings = icebreak_discord_proto::settings::ServerPrivacy {
            direct_messages: privacy.direct_messages,
            message_requests: privacy.message_requests,
            activity_status: privacy.activity_status,
            activity_joining: privacy.activity_joining,
        };
        let result = discord
            .set_server_privacy(&guild, settings)
            .await
            .map_err(|error| {
                tracing::warn!(
                    error = format!("{error:#}"),
                    guild,
                    "could not save server privacy settings"
                );
                format!("Couldn't save privacy settings: {error}")
            });
        let _ = events.send(Event::Server(ServerEvent::ServerPrivacySaved {
            server,
            result,
        }));
    });
}

pub(super) fn voice_regions(
    regions: Vec<icebreak_discord_api::service::VoiceRegion>,
) -> Vec<icebreak_model::chat::VoiceRegion> {
    regions
        .into_iter()
        .map(|region| icebreak_model::chat::VoiceRegion {
            id: region.id,
            name: region.name,
        })
        .collect()
}

pub(super) fn manage_channel(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) {
    use icebreak_model::chat::{ChannelKind, ChannelSettings};
    let discord = match discord {
        Ok(discord) => discord.clone(),
        Err(why) => {
            let _ = events.send(match command {
                Command::Server(ServerCommand::ChannelSettings { room, .. }) => {
                    Event::Server(ServerEvent::ChannelLoaded {
                        room,
                        result: Err(why.into()),
                    })
                }
                _ => Event::Server(ServerEvent::ChannelSaved(Err(why.into()))),
            });
            return;
        }
    };
    let events = events.clone();
    let channel = |room: &str| discord::parse_room(room).map(|(_, channel)| channel.to_owned());
    let settings = |settings: &ChannelSettings| icebreak_discord_api::service::ChannelSettings {
        name: settings.name.clone(),
        overwrites: Vec::new(),
        topic: settings.topic.clone(),
        slowmode: settings.slowmode,
        nsfw: settings.nsfw,
        rtc_region: settings.rtc_region.clone(),
    };
    tokio::spawn(async move {
        let (result, what) = match command {
            Command::Server(ServerCommand::ChannelSettings { room, voice }) => {
                let result = match discord::parse_room(&room) {
                    Some((guild, id)) => async {
                        let regions = async {
                            if voice {
                                discord.voice_regions(Some(guild)).await
                            } else {
                                Ok(Vec::new())
                            }
                        };
                        let (known, regions) = tokio::join!(discord.channel_settings(id), regions);
                        let known = known?;
                        let voice_regions_unavailable = regions.is_err();
                        Ok::<_, anyhow::Error>(ChannelSettings {
                            private: false,
                            name: known.name,
                            topic: known.topic,
                            slowmode: known.slowmode,
                            nsfw: known.nsfw,
                            rtc_region: known.rtc_region,
                            voice_regions: voice_regions(regions.unwrap_or_default()).into(),
                            voice_regions_unavailable,
                        })
                    }
                    .await
                    .map_err(|error| format!("Couldn't load the channel: {error}")),
                    None => Err(NOT_DISCORD.into()),
                };
                let _ = events.send(Event::Server(ServerEvent::ChannelLoaded { room, result }));
                return;
            }
            Command::Server(ServerCommand::CreateChannel {
                server,
                kind,
                parent,
                copy_of,
                overwrites,
                settings: chosen,
            }) => {
                let guild = discord::parse_server(&server)
                    .unwrap_or_default()
                    .to_owned();
                let code = match kind {
                    ChannelKind::Text => 0,
                    ChannelKind::Voice => 2,
                    ChannelKind::Category => 4,
                    ChannelKind::Announcement => 5,
                    ChannelKind::Stage => 13,
                    ChannelKind::Forum => 15,
                };
                let parent = parent.as_deref().and_then(channel);
                let copy_of = copy_of.as_deref().and_then(channel);
                let chosen = icebreak_discord_api::service::ChannelSettings {
                    overwrites: crate::discord_text::overwrites::wire(&overwrites),
                    ..settings(&chosen)
                };
                let made = discord
                    .stepping_up(|| {
                        discord.create_channel(
                            &guild,
                            code,
                            parent.as_deref(),
                            copy_of.as_deref(),
                            &chosen,
                        )
                    })
                    .await
                    .map(|id| Some(discord::room_id(&guild, &id)));
                (made, "make the channel")
            }
            Command::Room(RoomCommand::EditThread { room, edit }) => {
                use icebreak_model::chat::ThreadEdit;
                let body = match edit {
                    ThreadEdit::Name(name) => serde_json::json!({"name": name}),
                    ThreadEdit::Tags(tags) => serde_json::json!({"applied_tags": tags}),
                    ThreadEdit::Archived(archived) => serde_json::json!({"archived": archived}),
                };
                let result = match channel(&room) {
                    Some(id) => discord
                        .stepping_up(|| discord.edit_thread(&id, &body))
                        .await
                        .map(|()| None),
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                (result, "update the thread")
            }
            Command::Server(ServerCommand::EditChannel {
                room,
                kind,
                settings: chosen,
                change_region,
            }) => {
                let chosen = settings(&chosen);
                let result = match channel(&room) {
                    Some(id) => discord
                        .stepping_up(|| {
                            discord.edit_channel(
                                &id,
                                kind == ChannelKind::Text,
                                &chosen,
                                change_region,
                            )
                        })
                        .await
                        .map(|()| None),
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                (result, "save the channel")
            }
            Command::Server(ServerCommand::DeleteChannel { room }) => {
                let result = match channel(&room) {
                    Some(id) => discord
                        .stepping_up(|| discord.delete_channel(&id))
                        .await
                        .map(|()| None),
                    None => Err(anyhow::anyhow!(NOT_DISCORD)),
                };
                (result, "delete the channel")
            }
            _ => return,
        };
        let result = result.map_err(|error| {
            tracing::warn!(error = format!("{error:#}"), "could not {what}");
            format!("Couldn't {what}: {error}")
        });
        let _ = events.send(Event::Server(ServerEvent::ChannelSaved(result)));
    });
}

/// Whether `muting` mutes, and for how many seconds; none for good.
pub(super) fn mute(muting: Muting) -> (bool, Option<u64>) {
    match muting {
        Muting::Off => (false, None),
        Muting::Minutes(minutes) => (true, Some(u64::from(minutes) * 60)),
        Muting::Always => (true, None),
    }
}

/// A change to notification settings as the Discord service takes it.
pub(super) fn notification_change(
    change: NotificationChange,
) -> icebreak_discord_proto::notifications::Change {
    use icebreak_discord_proto::notifications::{Change, Level};
    match change {
        NotificationChange::Mute(muting) => {
            let (muted, seconds) = mute(muting);
            Change::Mute { muted, seconds }
        }
        NotificationChange::Level(level) => Change::Level(level.map(|level| match level {
            NotifyLevel::All => Level::All,
            NotifyLevel::Mentions => Level::Mentions,
            NotifyLevel::Nothing => Level::Nothing,
        })),
        NotificationChange::HideMuted(on) => Change::HideMutedChannels(on),
        NotificationChange::SuppressEveryone(on) => Change::SuppressEveryone(on),
        NotificationChange::SuppressRoles(on) => Change::SuppressRoles(on),
    }
}
