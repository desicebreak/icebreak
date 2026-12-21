use super::*;

/// The call, or the answer that says why it isn't one.
pub(in super::super) fn parse(request: &HostCall) -> Result<MoreCall, HostReturn> {
    match request.method.as_str() {
        call::method::MESSAGES_SUPPRESS_EMBEDS => {
            parsed::<call::SuppressEmbeds>(request).map(|asked| MoreCall::SuppressEmbeds {
                room: asked.room,
                message: asked.message,
                suppress: asked.suppress,
            })
        }
        call::method::DISCORD_UNFURL => {
            let asked = parsed::<call::Unfurl>(request)?;
            if asked.urls.is_empty() || asked.urls.len() > call::Unfurl::URLS {
                return Err(HostReturn::Error {
                    message: format!("`discord.unfurl` takes 1 to {} links", call::Unfurl::URLS),
                });
            }
            if let Some(url) = asked.urls.iter().find(|url| {
                !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 2048
            }) {
                return Err(HostReturn::Error {
                    message: format!("`{url}` isn't a web link"),
                });
            }
            Ok(MoreCall::Unfurl { urls: asked.urls })
        }
        call::method::VOICE_SET_PERSON_VOLUME => {
            let asked = parsed::<call::PersonVolume>(request)?;
            if asked.percent > 400 {
                return Err(HostReturn::Error {
                    message: "a person's volume is 0 to 400 percent, as Icebreak's slider goes"
                        .to_owned(),
                });
            }
            Ok(MoreCall::SetPersonVolume {
                person: asked.person,
                stream: asked.stream,
                percent: asked.percent,
            })
        }
        call::method::VOICE_PERSON_VOLUME => {
            parsed::<call::PersonVolumeGet>(request).map(|asked| MoreCall::PersonVolume {
                person: asked.person,
                stream: asked.stream,
            })
        }
        call::method::DISCORD_REACTION_USERS => {
            let asked = parsed::<call::ReactionUsers>(request)?;
            if asked.emoji.trim().is_empty() || asked.emoji.len() > 128 {
                return Err(HostReturn::Error {
                    message: "`discord.reaction_users` needs the emoji, as Discord writes it"
                        .to_owned(),
                });
            }
            Ok(MoreCall::ReactionUsers {
                room: asked.room,
                message: asked.message,
                emoji: asked.emoji,
                burst: asked.burst,
                after: asked.after,
                limit: asked.limit.unwrap_or(100).clamp(1, 100),
            })
        }
        call::method::ROOMS_OVERWRITES => parsed::<call::RoomOverwrites>(request)
            .map(|asked| MoreCall::Overwrites { room: asked.room }),
        call::method::ROOMS_HIDDEN => {
            parsed::<call::HiddenRooms>(request).map(|asked| MoreCall::HiddenRooms {
                server: asked.server,
            })
        }
        call::method::RELATIONSHIPS_ADD => {
            let asked = parsed::<call::RelationshipAdd>(request)?;
            if asked.person.is_none() == asked.username.is_none() {
                return Err(HostReturn::Error {
                    message: "`relationships.add` takes a `person` or a `username`, one of them"
                        .to_owned(),
                });
            }
            Ok(MoreCall::Befriend {
                person: asked.person,
                username: asked.username,
            })
        }
        call::method::RELATIONSHIPS_REMOVE => {
            parsed::<call::RelationshipRemove>(request).map(|asked| MoreCall::Unfriend {
                person: asked.person,
            })
        }
        call::method::FRIENDS_INVITES => Ok(MoreCall::FriendInvites),
        call::method::FRIENDS_INVITE_CREATE => Ok(MoreCall::FriendInviteCreate),
        call::method::FRIENDS_INVITES_REVOKE => Ok(MoreCall::FriendInvitesRevoke),
        call::method::CHANNELS_CREATE => {
            let asked = parsed::<call::ChannelCreate>(request)?;
            channel_create(asked)
        }
        call::method::CHANNELS_DELETE => parsed::<call::ChannelDelete>(request)
            .map(|asked| MoreCall::ChannelDelete { room: asked.room }),
        call::method::INVITES_CREATE => {
            parsed::<call::InviteCreate>(request).map(|asked| MoreCall::InviteCreate {
                room: asked.room,
                max_age: asked.max_age,
                max_uses: asked.max_uses,
                temporary: asked.temporary,
            })
        }
        call::method::INVITES_GET => {
            let asked = parsed::<call::InviteGet>(request)?;
            let code = asked
                .code
                .trim()
                .trim_start_matches("https://")
                .trim_start_matches("discord.gg/")
                .trim_start_matches("discord.com/invite/")
                .to_owned();
            if code.is_empty() || code.len() > 64 || code.contains(['/', '?', '#']) {
                return Err(HostReturn::Error {
                    message: format!("`{}` isn't an invite's code", asked.code),
                });
            }
            Ok(MoreCall::InviteGet { code })
        }
        call::method::SERVERS_SET_INVITES_DISABLED => {
            parsed::<call::InvitesDisabled>(request).map(|asked| MoreCall::InvitesDisabled {
                server: asked.server,
                disabled: asked.disabled,
            })
        }
        call::method::VOICE_SET_CAMERA => {
            parsed::<call::SetCamera>(request).map(|asked| MoreCall::Camera { on: asked.on })
        }
        call::method::VOICE_GO_LIVE => {
            let asked = parsed::<call::GoLive>(request)?;
            if let Some(resolution) = &asked.resolution
                && !["480", "720", "1080", "1440", "source"].contains(&resolution.as_str())
            {
                return Err(HostReturn::Error {
                    message: format!(
                        "`{resolution}` isn't a resolution: 480, 720, 1080, 1440 or source"
                    ),
                });
            }
            if asked.fps.is_some_and(|fps| !(1..=120).contains(&fps)) {
                return Err(HostReturn::Error {
                    message: "a stream's fps is 1 to 120, as the encoder takes it".to_owned(),
                });
            }
            if let Some(source) = &asked.source
                && !call::ShareSource::KINDS.contains(&source.kind.as_str())
            {
                return Err(HostReturn::Error {
                    message: format!("`{}` isn't a source: screen, window or camera", source.kind),
                });
            }
            if let Some(audio) = &asked.audio
                && !call::ShareSource::AUDIO.contains(&audio.as_str())
            {
                return Err(HostReturn::Error {
                    message: format!("`{audio}` isn't a share's sound: all, off or window"),
                });
            }
            if asked.audio.as_deref() == Some("window")
                && asked
                    .source
                    .as_ref()
                    .is_none_or(|source| source.kind != "window")
            {
                return Err(HostReturn::Error {
                    message: "a window's sound goes with a window's share: give a window source"
                        .to_owned(),
                });
            }
            Ok(MoreCall::GoLive {
                resolution: asked.resolution,
                fps: asked.fps,
                source: asked.source,
                audio: asked.audio,
            })
        }
        call::method::VOICE_STOP_LIVE => Ok(MoreCall::StopLive),
        call::method::MESSAGES_PIN => {
            parsed::<call::PinMessage>(request).map(|asked| MoreCall::Pin {
                room: asked.room,
                message: asked.message,
                pinned: asked.pinned,
            })
        }
        call::method::COMPOSER_REPLY_PING => {
            parsed::<call::ComposerReplyPing>(request).map(MoreCall::ComposerReplyPing)
        }
        call::method::PEOPLE_PLATFORMS => {
            let mut asked = parsed::<call::PeoplePlatforms>(request)?;
            if asked.people.len() > call::PeoplePlatforms::MOST {
                return Err(HostReturn::Error {
                    message: format!(
                        "`people.platforms` takes at most {} people at once",
                        call::PeoplePlatforms::MOST
                    ),
                });
            }
            for person in &mut asked.people {
                *person = person.strip_prefix("discord:").unwrap_or(person).to_owned();
            }
            Ok(MoreCall::PeoplePlatforms(asked))
        }
        call::method::UI_LINK_OPTIONS => {
            parsed::<call::UiLinkOptions>(request).map(MoreCall::UiLinkOptions)
        }
        call::method::VOICE_DECLINE => {
            let asked = parsed::<call::VoiceDecline>(request)?;
            if asked.room.is_empty() {
                return Err(HostReturn::Error {
                    message: "`voice.decline` names the ringing room".to_owned(),
                });
            }
            Ok(MoreCall::VoiceDecline(asked))
        }
        call::method::VOICE_IGNORE_CALL => {
            let asked = parsed::<call::VoiceIgnoreCall>(request)?;
            if asked.room.is_empty() {
                return Err(HostReturn::Error {
                    message: "`voice.ignore_call` names the room whose calls stay quiet".to_owned(),
                });
            }
            Ok(MoreCall::VoiceIgnoreCall(asked))
        }
        call::method::UI_OPEN_PAGE => {
            let asked = parsed::<call::UiOpenPage>(request)?;
            if !asked.known() {
                return Err(HostReturn::Error {
                    message: format!(
                        "`{}` isn't a page Icebreak has: one of {}, or settings/<section>",
                        asked.page,
                        call::UiOpenPage::PAGES.join(", ")
                    ),
                });
            }
            Ok(MoreCall::UiOpenPage(asked))
        }
        call::method::PRIVACY_REQUEST => {
            let mut asked = parsed::<call::PrivacyRequest>(request)?;
            // A reason is a line in Settings: cut, not refused.
            if let Some(reason) = asked.reason.as_mut() {
                let trimmed = reason.trim();
                *reason = trimmed.chars().take(call::PrivacyRequest::REASON).collect();
            }
            asked.reason = asked.reason.filter(|reason| !reason.is_empty());
            Ok(MoreCall::PrivacyRequest(asked))
        }
        call::method::PRIVACY_STATE => {
            parsed::<call::PrivacyState>(request).map(MoreCall::PrivacyState)
        }
        call::method::UI_HIDE_PARTS => {
            let asked: call::UiHideParts = parsed(request)?;
            if asked.parts.len() > call::UiHideParts::MAX_PARTS {
                return Err(HostReturn::Error {
                    message: format!(
                        "a plugin hides at most {} parts at once",
                        call::UiHideParts::MAX_PARTS
                    ),
                });
            }
            Ok(MoreCall::UiHideParts(asked))
        }
        call::method::UI_SET_COLORS => {
            let asked: call::UiSetColors = parsed(request)?;
            if asked.colors.len() > icebreak_plugins_ui::ui::COLOURS.len() {
                return Err(HostReturn::Error {
                    message: format!(
                        "Icebreak has {} colours; a plugin sets at most those",
                        icebreak_plugins_ui::ui::COLOURS.len()
                    ),
                });
            }
            Ok(MoreCall::UiSetColors(asked))
        }
        call::method::UI_COLORS => parsed::<call::UiColors>(request).map(MoreCall::UiColors),
        call::method::PRESENCE_IDLE_OPTIONS => {
            let asked: call::PresenceIdleOptions = parsed(request)?;
            if asked
                .after_minutes
                .is_some_and(|minutes| minutes > call::PresenceIdleOptions::MAX_MINUTES)
            {
                return Err(HostReturn::Error {
                    message: format!(
                        "after_minutes is 0 (never idle) to {}",
                        call::PresenceIdleOptions::MAX_MINUTES
                    ),
                });
            }
            Ok(MoreCall::PresenceIdleOptions(asked))
        }
        call::method::PRESENCE_WAKE => {
            parsed::<call::PresenceWake>(request).map(MoreCall::PresenceWake)
        }
        call::method::UI_SET_TABS => {
            let asked: call::UiSetTabs = parsed(request)?;
            check_tabs(&asked).map_err(|message| HostReturn::Error { message })?;
            Ok(MoreCall::UiSetTabs(asked))
        }
        call::method::UI_CLEAR_TABS => {
            parsed::<call::UiClearTabs>(request).map(MoreCall::UiClearTabs)
        }
        call::method::UI_SET_COLUMN => {
            let asked: call::UiSetColumn = parsed(request)?;
            check_column(&asked).map_err(|message| HostReturn::Error { message })?;
            Ok(MoreCall::UiSetColumn(asked))
        }
        call::method::UI_CLEAR_COLUMN => {
            parsed::<call::UiClearColumn>(request).map(MoreCall::UiClearColumn)
        }
        call::method::UI_OPEN_FOLDER => {
            let asked: call::UiOpenFolder = parsed(request)?;
            if asked.folder.is_empty() || asked.folder.len() > call::UiOpenFolder::ID_BYTES {
                return Err(HostReturn::Error {
                    message: format!(
                        "a folder's id is 1 to {} bytes",
                        call::UiOpenFolder::ID_BYTES
                    ),
                });
            }
            Ok(MoreCall::UiOpenFolder(asked))
        }
        call::method::VOICE_SOUNDBOARD_PLAY => {
            let mut asked = parsed::<call::VoiceSoundboardPlay>(request)?;
            let snowflake = |id: &str| {
                !id.is_empty() && id.len() <= 20 && id.bytes().all(|b| b.is_ascii_digit())
            };
            if !snowflake(&asked.sound) {
                return Err(HostReturn::Error {
                    message: format!("`{}` isn't a soundboard sound's id", asked.sound),
                });
            }
            if let Some(server) = asked.server.as_mut() {
                // A plugin that kept `discord:<guild>` names the same server.
                if let Some(bare) = server.strip_prefix("discord:") {
                    *server = bare.to_owned();
                }
                if !snowflake(server) {
                    return Err(HostReturn::Error {
                        message: format!("`{server}` isn't a server's id"),
                    });
                }
            }
            Ok(MoreCall::VoiceSoundboardPlay(asked))
        }
        call::method::AUDIO_PLAY_BUILTIN => {
            let mut asked = parsed::<call::AudioPlayBuiltin>(request)?;
            let Some(event) = icebreak_plugin_api::account::builtin_sound(&asked.sound) else {
                return Err(HostReturn::Error {
                    message: format!(
                        "`{}` isn't one of the sounds Icebreak plays: {}, or Discord's {}",
                        asked.sound,
                        icebreak_plugin_api::account::SOUND_EVENTS.join(", "),
                        icebreak_plugin_api::account::DISCORD_SOUNDS
                            .iter()
                            .map(|(name, _)| *name)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                });
            };
            asked.sound = event.to_owned();
            Ok(MoreCall::AudioPlayBuiltin(asked))
        }
        call::method::UI_FOCUS_BESIDE => {
            let asked: call::UiFocusBeside = parsed(request)?;
            if !call::UiFocusBeside::TO.contains(&asked.to.as_str()) {
                return Err(HostReturn::Error {
                    message: format!(
                        "typing goes `beside`, to `main` or to the `other` side, not `{}`",
                        asked.to
                    ),
                });
            }
            Ok(MoreCall::UiFocusBeside(asked))
        }
        call::method::UI_MARK_BESIDE => {
            parsed::<call::UiMarkBeside>(request).map(MoreCall::UiMarkBeside)
        }
        call::method::UI_FOLD_PANES => {
            let asked: call::UiFoldPanes = parsed(request)?;
            for (pane, fold) in [("sidebar", &asked.sidebar), ("members", &asked.members)] {
                if let Some(message) = fold.as_ref().and_then(|fold| fold.refusal(pane)) {
                    return Err(HostReturn::Error { message });
                }
            }
            Ok(MoreCall::UiFoldPanes(asked))
        }
        call::method::UI_PIN_PANE => {
            let asked: call::UiPinPane = parsed(request)?;
            if !matches!(asked.pane.as_str(), "sidebar" | "members") {
                return Err(HostReturn::Error {
                    message: format!(
                        "the panes are `sidebar` and `members`, not `{}`",
                        asked.pane
                    ),
                });
            }
            Ok(MoreCall::UiPinPane(asked))
        }
        _ => Err(HostReturn::Unsupported),
    }
}

/// `channels.create`'s body as Discord takes it, or why it isn't one.
pub(super) fn channel_create(asked: call::ChannelCreate) -> Result<MoreCall, HostReturn> {
    let refuse = |message: String| Err(HostReturn::Error { message });
    let name = asked.name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        return refuse("a channel's name is 1 to 100 characters".to_owned());
    }
    let kind = match asked.kind.as_str() {
        "text" => 0,
        "voice" => 2,
        "category" => 4,
        "announcement" => 5,
        "stage" => 13,
        "forum" => 15,
        other => {
            return refuse(format!(
                "`{other}` isn't a channel kind: text, voice, category, announcement, stage or forum"
            ));
        }
    };
    let mut overwrites = Vec::new();
    for overwrite in &asked.overwrites {
        let kind = match overwrite.kind.as_str() {
            "role" => 0,
            "member" => 1,
            other => {
                return refuse(format!(
                    "an overwrite's kind is role or member, not `{other}`"
                ));
            }
        };
        if overwrite.allow.parse::<u64>().is_err() || overwrite.deny.parse::<u64>().is_err() {
            return refuse(
                "an overwrite's allow and deny are bit fields as decimal strings".to_owned(),
            );
        }
        overwrites.push(serde_json::json!({
            "id": overwrite.id, "type": kind, "allow": overwrite.allow, "deny": overwrite.deny,
        }));
    }
    let mut body = serde_json::json!({ "name": name, "type": kind });
    if let Some(parent) = asked.parent.filter(|_| kind != 4) {
        body["parent_id"] =
            serde_json::Value::String(parent.rsplit(':').next().unwrap_or(&parent).to_owned());
    }
    if let Some(topic) = asked.topic {
        body["topic"] = serde_json::Value::String(topic);
    }
    if !overwrites.is_empty() {
        body["permission_overwrites"] = serde_json::Value::Array(overwrites);
    }
    Ok(MoreCall::ChannelCreate {
        server: asked.server,
        body,
    })
}
