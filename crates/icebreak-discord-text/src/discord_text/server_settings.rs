//! A Discord server's settings: fetching a page as it opens, reading a
//! picture chosen for the server, and saving what changed; and the
//! two-factor prompts Discord asks of moderation and of the settings. See
//! "Server settings" in docs/discord/server-settings.md.

use icebreak_discord_api::mfa;
use icebreak_discord_proto::server_settings::{
    Ban as DiscordBan, GuildSettings as DiscordSettings,
};
use serde_json::{Map, Value};

use super::{
    commands::NOT_DISCORD,
    own_profile::{picture, read_shaped},
    *,
};
use icebreak_protocol::chat::{
    Ban, BansAction, GuildSettings, MfaMethod, RoleMember, ServerIntegration, ServerPicture,
    ServerSettingsChange, ServerSettingsExtraAction, ServerSettingsExtraOutcome,
    ServerSettingsPage, ServerTemplate, ServerWebhook, ServerWidget, SettingsSection,
};

mod bodies;
pub(super) mod games;
mod manage;
mod managing;
mod tag;

use bodies::{extra, integrations, profile_body, save_guild, template, widget_invites};
use games::{open_profile, server_profile};

/// A server icon as Discord's client crops it, and its preview at the
/// size Server Profile shows it.
const ICON: (u32, u32) = (1024, 1024);
const ICON_PREVIEW: (u32, u32) = (128, 128);
/// A banner and an invite background, 16 by 9 as Discord recommends them,
/// and their previews at the size Boost Perks shows them.
const BACKGROUND: (u32, u32) = (1920, 1080);
const BACKGROUND_PREVIEW: (u32, u32) = (480, 270);
/// A role icon, square, well over the 64 pixels Discord recommends and
/// under its 256 KB, and its preview at the size the editor shows it.
const ROLE_ICON: (u32, u32) = (128, 128);
const ROLE_ICON_PREVIEW: (u32, u32) = (64, 64);

/// Carries out a command about a server's settings or a two-factor prompt,
/// or gives back any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let events = events.clone();
    match command {
        Command::Account(AccountCommand::FinishMfa { id, method, code }) => {
            let discord = match discord {
                Ok(discord) => discord.clone(),
                Err(why) => {
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::MfaFinished {
                            id,
                            result: Err(why.into()),
                        },
                    ));
                    return None;
                }
            };
            tokio::spawn(async move {
                let result = discord
                    .finish_mfa(id, discord_method(method), &code)
                    .await
                    .map_err(|error| {
                        tracing::info!(
                            error = format!("{error:#}"),
                            "Discord refused a 2FA confirmation"
                        );
                        error.to_string()
                    });
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::MfaFinished { id, result },
                ));
            });
        }
        Command::Account(AccountCommand::TextMfa(id)) => {
            let discord = match discord {
                Ok(discord) => discord.clone(),
                Err(why) => {
                    let _ = events.send(Event::Account(
                        Network::Discord,
                        AccountEvent::MfaTexted {
                            id,
                            result: Err(why.into()),
                        },
                    ));
                    return None;
                }
            };
            tokio::spawn(async move {
                let result = discord
                    .send_mfa_sms(id)
                    .await
                    .map_err(|error| format!("Discord didn't send a code: {error}"));
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::MfaTexted { id, result },
                ));
            });
        }
        Command::Account(AccountCommand::CancelMfa(id)) => {
            if let Ok(discord) = discord {
                discord.cancel_mfa(id);
            }
        }
        Command::Server(ServerCommand::ServerSettings { server, section }) => {
            let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
                let why = discord.err().unwrap_or(NOT_DISCORD);
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsLoaded {
                    server,
                    section,
                    result: Err(why.into()),
                }));
                return None;
            };
            let (discord, guild) = (discord.clone(), guild.to_owned());
            if section == SettingsSection::Profile {
                tokio::spawn(async move { open_profile(&discord, &guild, server, &events).await });
                return None;
            }
            tokio::spawn(async move {
                let result = match section {
                    SettingsSection::Profile => discord
                        .guild_profile(&guild)
                        .await
                        .map(|profile| ServerSettingsPage::Profile(server_profile(profile))),
                    SettingsSection::Tag => tag::page(&discord, &guild).await,
                    SettingsSection::Engagement
                    | SettingsSection::BoostPerks
                    | SettingsSection::Safety => discord
                        .guild_settings(&guild)
                        .await
                        .map(|settings| ServerSettingsPage::Guild(guild_settings(settings))),
                    SettingsSection::Roles => discord
                        .roles_page(&guild)
                        .await
                        .map(|roles| ServerSettingsPage::Roles(super::roles::page(roles))),
                    SettingsSection::AuditLog => discord
                        .audit_log(&guild, None, None, None)
                        .await
                        .map(|log| ServerSettingsPage::AuditLog(super::audit_log::parse(&log))),
                    SettingsSection::Members => {
                        let query = Default::default();
                        // Without the settings, the page only leaves out
                        // the switch they hold.
                        let (found, settings) = tokio::join!(
                            super::people::members(&discord, &guild, &server, &query, &events),
                            discord.guild_settings(&guild)
                        );
                        found
                            .map(|(members, total)| ServerSettingsPage::Members {
                                members,
                                total,
                                settings: settings.ok().map(guild_settings).map(Box::new),
                            })
                            .map_err(anyhow::Error::msg)
                    }
                    SettingsSection::Emoji => {
                        let (emojis, settings) = tokio::join!(
                            super::expressions::emojis(&discord, &guild),
                            discord.guild_settings(&guild)
                        );
                        emojis.and_then(|emojis| {
                            Ok(ServerSettingsPage::Emoji {
                                emojis,
                                settings: guild_settings(settings?),
                            })
                        })
                    }
                    SettingsSection::Stickers => {
                        let (stickers, settings) = tokio::join!(
                            super::expressions::stickers(&discord, &guild),
                            discord.guild_settings(&guild)
                        );
                        stickers.and_then(|stickers| {
                            Ok(ServerSettingsPage::Stickers {
                                stickers,
                                settings: guild_settings(settings?),
                            })
                        })
                    }
                    SettingsSection::Soundboard => {
                        let (sounds, settings) = tokio::join!(
                            super::expressions::sounds(&discord, &guild),
                            discord.guild_settings(&guild)
                        );
                        sounds.and_then(|sounds| {
                            Ok(ServerSettingsPage::Soundboard {
                                sounds,
                                settings: guild_settings(settings?),
                            })
                        })
                    }
                    SettingsSection::Invites => {
                        let (invites, settings) = tokio::join!(
                            super::people::list(&discord, &guild),
                            discord.guild_settings(&guild)
                        );
                        match (invites, settings) {
                            (Ok(invites), Ok(settings)) => Ok(ServerSettingsPage::Invites {
                                invites,
                                settings: guild_settings(settings),
                            }),
                            (Err(error), _) => Err(anyhow::Error::msg(error)),
                            (_, Err(error)) => Err(error),
                        }
                    }
                    SettingsSection::Bans => discord
                        .bans(&guild, None)
                        .await
                        .map(|bans| ServerSettingsPage::Bans(bans.into_iter().map(ban).collect())),
                    // Its own command asks for it, by what this account
                    // may see.
                    SettingsSection::Integrations => {
                        integrations(&discord, &guild, true, true).await
                    }
                    SettingsSection::Access => managing::access(&discord, &guild).await,
                    SettingsSection::AutoMod => managing::automod(&discord, &guild).await,
                    SettingsSection::Community => managing::community(&discord, &guild).await,
                    SettingsSection::Template => {
                        discord.guild_templates(&guild).await.map(|list| {
                            ServerSettingsPage::Template(list.into_iter().next().map(template))
                        })
                    }
                };
                let result = result.map_err(|error| {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not fetch server settings"
                    );
                    format!("Discord didn't send the server's settings: {error}")
                });
                let invites = section == SettingsSection::Engagement && shows_widget(&result);
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsLoaded {
                    server: server.clone(),
                    section,
                    result,
                }));
                if invites {
                    widget_invites(&discord, &guild, server, &events).await;
                }
            });
        }
        Command::Server(ServerCommand::ServerPicture { kind, path }) => {
            tokio::task::spawn_blocking(move || {
                let result = match kind {
                    ServerPicture::Icon => read_shaped(&path, ICON, ICON_PREVIEW, "a server icon"),
                    ServerPicture::Banner => {
                        read_shaped(&path, BACKGROUND, BACKGROUND_PREVIEW, "a server banner")
                    }
                    ServerPicture::Splash => read_shaped(
                        &path,
                        BACKGROUND,
                        BACKGROUND_PREVIEW,
                        "an invite background",
                    ),
                    ServerPicture::RoleIcon => {
                        read_shaped(&path, ROLE_ICON, ROLE_ICON_PREVIEW, "a role icon")
                    }
                    ServerPicture::Webhook => {
                        read_shaped(&path, ICON, ICON_PREVIEW, "a webhook's picture")
                    }
                    ServerPicture::Emoji => super::expressions::read_emoji(&path),
                    ServerPicture::Sticker => super::expressions::read_sticker(&path),
                };
                let _ = events.send(Event::Server(ServerEvent::ServerPicture {
                    kind,
                    path,
                    result,
                }));
            });
        }
        Command::Server(ServerCommand::SaveServerSettings { server, change }) => {
            let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
                let why = discord.err().unwrap_or(NOT_DISCORD);
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsSaved {
                    server,
                    result: Err(why.into()),
                }));
                return None;
            };
            let (discord, guild) = (discord.clone(), guild.to_owned());
            tokio::spawn(async move {
                let widget = matches!(
                    *change,
                    ServerSettingsChange::Guild {
                        widget: Some(_),
                        ..
                    }
                );
                let result = match *change {
                    ServerSettingsChange::Profile { .. } => {
                        let body = profile_body(&change);
                        drop(change);
                        discord
                            .stepping_up(|| discord.save_guild_profile(&guild, &body))
                            .await
                            .map(|profile| ServerSettingsPage::Profile(server_profile(profile)))
                    }
                    ServerSettingsChange::Guild { .. } | ServerSettingsChange::Safety { .. } => {
                        save_guild(&discord, &guild, *change)
                            .await
                            .map(|settings| ServerSettingsPage::Guild(guild_settings(settings)))
                    }
                    ServerSettingsChange::Roles { positions, role } => {
                        super::roles::save(&discord, &guild, positions, role).await
                    }
                    ServerSettingsChange::Tag(change) => tag::save(&discord, &guild, &change).await,
                    ServerSettingsChange::Vanity { code, rest } => {
                        tag::save_vanity(&discord, &guild, code.as_deref(), rest.as_deref()).await
                    }
                    ServerSettingsChange::MfaLevel(level) => discord
                        .stepping_up(|| discord.set_mfa_level(&guild, level))
                        .await
                        .map(|settings| ServerSettingsPage::Guild(guild_settings(settings))),
                    ServerSettingsChange::Access(change) => {
                        managing::save_access(&discord, &guild, change).await
                    }
                    ServerSettingsChange::AutoMod(rule) => {
                        managing::save_rule(&discord, &guild, &rule)
                            .await
                            .map(|rule| ServerSettingsPage::AutoModRule(Box::new(rule)))
                    }
                    ServerSettingsChange::Community(change) => {
                        managing::save_community(&discord, &guild, change).await
                    }
                };
                let result = result.map_err(|error| {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not save server settings"
                    );
                    format!("Couldn't save the changes: {error}")
                });
                let invites = widget && shows_widget(&result);
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsSaved {
                    server: server.clone(),
                    result,
                }));
                if invites {
                    widget_invites(&discord, &guild, server, &events).await;
                }
            });
        }
        Command::Server(ServerCommand::Bans { server, action }) => {
            let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
                let why = discord.err().unwrap_or(NOT_DISCORD).to_owned();
                let _ = events.send(match action {
                    BansAction::Unban(user) => Event::Server(ServerEvent::Unbanned {
                        server,
                        user,
                        result: Err(why),
                    }),
                    BansAction::Trace(user) => Event::Server(ServerEvent::BanTraced {
                        server,
                        user,
                        found: None,
                    }),
                    BansAction::More(_) | BansAction::Search(_) => {
                        Event::Server(ServerEvent::BansLoaded {
                            server,
                            searched: matches!(action, BansAction::Search(_)),
                            result: Err(why),
                        })
                    }
                });
                return None;
            };
            let (discord, guild) = (discord.clone(), guild.to_owned());
            tokio::spawn(async move { bans(&discord, &guild, server, action, &events).await });
        }
        Command::Server(ServerCommand::ServerIntegrations {
            server,
            webhooks,
            integrations: bots,
        }) => {
            let section = SettingsSection::Integrations;
            let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
                let why = discord.err().unwrap_or(NOT_DISCORD);
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsLoaded {
                    server,
                    section,
                    result: Err(why.into()),
                }));
                return None;
            };
            let (discord, guild) = (discord.clone(), guild.to_owned());
            tokio::spawn(async move {
                let result = integrations(&discord, &guild, webhooks, bots)
                    .await
                    .map_err(|error| {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not fetch server settings"
                        );
                        format!("Discord didn't send the server's settings: {error}")
                    });
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsLoaded {
                    server,
                    section,
                    result,
                }));
            });
        }
        Command::Server(ServerCommand::ServerSettingsExtra { server, action }) => {
            let (Ok(discord), Some(guild)) = (discord, discord::parse_server(&server)) else {
                let why = discord.err().unwrap_or(NOT_DISCORD).to_owned();
                let _ = events.send(Event::Server(ServerEvent::ServerSettingsExtraDone {
                    server,
                    result: Err(why),
                }));
                return None;
            };
            let (discord, guild) = (discord.clone(), guild.to_owned());
            tokio::spawn(async move {
                extra(&discord, &guild, server, *action, &events).await;
            });
        }
        other => return Some(other),
    }
    None
}

/// Does what Bans asked, and says how it went.
async fn bans(
    discord: &Discord,
    guild: &str,
    server: String,
    action: BansAction,
    events: &UnboundedSender<Event>,
) {
    let (searched, result) = match action {
        BansAction::Unban(user) => {
            let result = discord
                .stepping_up(|| discord.unban(guild, &user))
                .await
                .map_err(|error| {
                    tracing::info!(error = format!("{error:#}"), "Discord kept a ban");
                    format!("Couldn't revoke the ban: {error}")
                });
            let _ = events.send(Event::Server(ServerEvent::Unbanned {
                server,
                user,
                result,
            }));
            return;
        }
        BansAction::Trace(user) => {
            let found = super::audit_log::ban(discord, guild, &user).await;
            let _ = events.send(Event::Server(ServerEvent::BanTraced {
                server,
                user,
                found,
            }));
            return;
        }
        BansAction::More(after) => (false, discord.bans(guild, Some(&after)).await),
        BansAction::Search(query) => (true, discord.search_bans(guild, &query).await),
    };
    let result = result
        .map(|bans| bans.into_iter().map(ban).collect())
        .map_err(|error| {
            tracing::warn!(error = format!("{error:#}"), "could not fetch bans");
            format!("Discord didn't send the bans: {error}")
        });
    let _ = events.send(Event::Server(ServerEvent::BansLoaded {
        server,
        searched,
        result,
    }));
}

/// A ban as Bans shows it: the user's display name, with their username
/// under it, or their username alone.
pub(super) fn ban(ban: DiscordBan) -> Ban {
    let user = ban.user;
    let (name, username) = match user.global_name {
        Some(name) => (name, Some(user.username)),
        None => (user.username, None),
    };
    Ban {
        user: RoleMember {
            id: user.id,
            name,
            username,
            avatar: user.avatar,
        },
        reason: ban.reason,
    }
}

/// A prompt's method as the Discord service names it.
fn discord_method(method: MfaMethod) -> mfa::Method {
    match method {
        MfaMethod::Passkey => mfa::Method::Webauthn,
        MfaMethod::App => mfa::Method::Totp,
        MfaMethod::Sms => mfa::Method::Sms,
        MfaMethod::Password => mfa::Method::Password,
        MfaMethod::Backup => mfa::Method::Backup,
    }
}

/// A method of a prompt's as Icebreak names it.
pub(super) fn method(method: mfa::Method) -> MfaMethod {
    match method {
        mfa::Method::Webauthn => MfaMethod::Passkey,
        mfa::Method::Totp => MfaMethod::App,
        mfa::Method::Sms => MfaMethod::Sms,
        mfa::Method::Password => MfaMethod::Password,
        mfa::Method::Backup => MfaMethod::Backup,
    }
}

/// Whether a page has a widget that's on, and no vanity invite to put by it.
fn shows_widget(page: &Result<ServerSettingsPage, String>) -> bool {
    matches!(page, Ok(ServerSettingsPage::Guild(settings))
        if settings.vanity.is_none() && settings.widget.as_ref().is_some_and(|w| w.enabled))
}

/// A server's settings as Icebreak shows them.
pub(super) fn guild_settings(settings: DiscordSettings) -> GuildSettings {
    GuildSettings {
        system_channel: settings.system_channel,
        system_flags: settings.system_flags,
        default_notifications: settings.default_notifications,
        afk_channel: settings.afk_channel,
        afk_timeout: settings.afk_timeout,
        banner: settings.banner,
        splash: settings.splash,
        progress_bar: settings.progress_bar,
        premium_tier: settings.premium_tier,
        features: settings.features,
        verification_level: settings.verification_level,
        explicit_content_filter: settings.explicit_content_filter,
        mfa_level: settings.mfa_level,
        alerts_channel: settings.alerts_channel,
        invites_paused_until: settings.invites_paused_until,
        dms_paused_until: settings.dms_paused_until,
        extra_emoji_slots: settings.extra_emoji_slots,
        widget: settings
            .widget
            .map(|(enabled, channel)| ServerWidget { enabled, channel }),
        widget_address: settings.widget_address,
        extra_sticker_slots: settings.extra_sticker_slots,
        extra_sound_slots: settings.extra_sound_slots,
        vanity: settings.vanity,
    }
}

#[cfg(test)]
mod tests;
