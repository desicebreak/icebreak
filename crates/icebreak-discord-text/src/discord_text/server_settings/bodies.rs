use super::*;
use icebreak_protocol::chat::ServiceRules;

/// What Discord's client sends for a change to Engagement, Boost Perks or
/// Safety Setup, for `PATCH /guilds/{id}`: only what changed.
pub(super) fn guild_body(change: &ServerSettingsChange) -> Value {
    let mut body = Map::new();
    if let ServerSettingsChange::Safety {
        features,
        alerts_channel,
    } = change
    {
        if let Some(features) = features {
            body.insert("features".into(), features.as_slice().into());
        }
        if let Some(channel) = alerts_channel {
            body.insert("safety_alerts_channel_id".into(), channel.as_str().into());
        }
        return Value::Object(body);
    }
    let ServerSettingsChange::Guild {
        system_channel,
        system_flags,
        default_notifications,
        afk_channel,
        afk_timeout,
        banner,
        splash,
        progress_bar,
        verification_level,
        explicit_content_filter,
        features,
        widget: _,
    } = change
    else {
        return Value::Object(body);
    };
    if let Some(channel) = system_channel {
        body.insert("system_channel_id".into(), channel.as_deref().into());
    }
    if let Some(flags) = system_flags {
        body.insert("system_channel_flags".into(), (*flags).into());
    }
    if let Some(level) = default_notifications {
        body.insert("default_message_notifications".into(), (*level).into());
    }
    if let Some(channel) = afk_channel {
        body.insert("afk_channel_id".into(), channel.as_deref().into());
    }
    if let Some(seconds) = afk_timeout {
        body.insert("afk_timeout".into(), (*seconds).into());
    }
    if let Some(banner) = banner {
        body.insert("banner".into(), picture(banner));
    }
    if let Some(splash) = splash {
        body.insert("splash".into(), picture(splash));
    }
    if let Some(shown) = progress_bar {
        body.insert("premium_progress_bar_enabled".into(), (*shown).into());
    }
    if let Some(level) = verification_level {
        body.insert("verification_level".into(), (*level).into());
    }
    if let Some(level) = explicit_content_filter {
        body.insert("explicit_content_filter".into(), (*level).into());
    }
    if let Some(features) = features {
        body.insert("features".into(), features.as_slice().into());
    }
    Value::Object(body)
}

/// Saves a change to a server's settings, its widget with a request of its
/// own, giving the settings as they then stand.
pub(super) async fn save_guild(
    discord: &Discord,
    guild: &str,
    change: ServerSettingsChange,
) -> anyhow::Result<DiscordSettings> {
    let body = guild_body(&change);
    let widget = match change {
        ServerSettingsChange::Guild { widget, .. } => widget,
        _ => None,
    };
    let saved = match body.as_object().is_some_and(Map::is_empty) {
        true => None,
        false => Some(
            discord
                .stepping_up(|| discord.save_guild_settings(guild, &body))
                .await?,
        ),
    };
    let widget = match widget {
        Some(widget) => {
            let body = serde_json::json!({"enabled": widget.enabled, "channel_id": widget.channel});
            let saved = discord.stepping_up(|| discord.save_widget(guild, &body));
            Some(saved.await?)
        }
        None => None,
    };
    let mut settings = match saved {
        Some(saved) => saved,
        None => discord.guild_settings(guild).await?,
    };
    if widget.is_some() {
        settings.widget = widget;
    }
    Ok(settings)
}

/// Sends a server's invites after Engagement shows its widget, for one to
/// put by the widget's image. Without them the page offers the image alone.
pub(super) async fn widget_invites(
    discord: &Discord,
    guild: &str,
    server: String,
    events: &UnboundedSender<Event>,
) {
    let result = super::super::people::list(discord, guild).await;
    let _ = events.send(Event::Server(ServerEvent::InvitesLoaded { server, result }));
}

/// What Discord's client sends for a change to a server's profile, for
/// `PATCH /guilds/{id}/profile`: only what changed.
pub(super) fn profile_body(change: &ServerSettingsChange) -> Value {
    let mut body = Map::new();
    let ServerSettingsChange::Profile {
        name,
        description,
        icon,
        banner,
        traits,
        games,
        visibility,
    } = change
    else {
        return Value::Object(body);
    };
    if let Some(name) = name {
        body.insert("name".into(), name.as_str().into());
    }
    if let Some(description) = description {
        body.insert("description".into(), description.as_str().into());
    }
    if let Some(icon) = icon {
        body.insert("icon".into(), picture(icon));
    }
    if let Some(color) = banner {
        body.insert("brand_color_primary".into(), format!("#{color:06x}").into());
    }
    if let Some(traits) = traits {
        let traits = traits.iter().enumerate().map(|(at, known)| {
            serde_json::json!({"emoji_id": null, "emoji_name": known.emoji,
                "emoji_animated": false, "label": known.label, "position": at})
        });
        body.insert("traits".into(), traits.collect());
    }
    if let Some(games) = games {
        body.insert("game_application_ids".into(), games.as_slice().into());
    }
    if let Some(visibility) = visibility {
        body.insert("visibility".into(), (*visibility).into());
    }
    Value::Object(body)
}

/// Integrations: the webhooks and the bots and apps, each only when asked
/// for, as Discord's client fetches each with its own permission.
pub(super) async fn integrations(
    discord: &Discord,
    guild: &str,
    webhooks: bool,
    bots: bool,
) -> anyhow::Result<ServerSettingsPage> {
    let (hooks, apps, accounts) = tokio::join!(
        async {
            match webhooks {
                true => discord.guild_webhooks(guild).await.map(Some),
                false => Ok(None),
            }
        },
        async {
            match bots {
                true => discord.guild_integrations(guild).await.map(Some),
                false => Ok(None),
            }
        },
        async {
            match bots {
                true => manage::accounts(discord).await,
                false => vec![],
            }
        },
    );
    Ok(ServerSettingsPage::Integrations {
        webhooks: hooks?.map(|list| list.into_iter().map(webhook).collect()),
        integrations: apps?.map(|list| list.into_iter().map(integration).collect()),
        accounts,
    })
}

pub(super) async fn extra(
    discord: &Discord,
    guild: &str,
    server: String,
    action: ServerSettingsExtraAction,
    events: &UnboundedSender<Event>,
) {
    let result = match action {
        ServerSettingsExtraAction::CreateWebhook { channel_id, name } => discord
            .create_webhook(&channel_id, &name)
            .await
            .map(|created| ServerSettingsExtraOutcome::WebhookCreated(webhook(created))),
        ServerSettingsExtraAction::ModifyWebhook {
            id,
            name,
            channel_id,
            picture,
        } => discord
            .modify_webhook(
                &id,
                &name,
                &channel_id,
                picture.as_ref().map(super::super::own_profile::picture),
            )
            .await
            .map(|changed| ServerSettingsExtraOutcome::WebhookChanged(webhook(changed))),
        ServerSettingsExtraAction::DeleteIntegration { id } => discord
            .delete_integration(guild, &id)
            .await
            .map(|()| ServerSettingsExtraOutcome::IntegrationDeleted(id)),
        ServerSettingsExtraAction::ConnectService { kind, id } => {
            manage::changed(discord, guild, discord.connect_service(guild, &kind, &id)).await
        }
        ServerSettingsExtraAction::SyncService { id } => {
            manage::changed(discord, guild, discord.sync_service(guild, &id)).await
        }
        ServerSettingsExtraAction::ModifyService { id, rules } => {
            manage::changed(discord, guild, manage::modify(discord, guild, &id, rules)).await
        }
        ServerSettingsExtraAction::LoadCommands { app } => {
            let result = manage::commands(discord, guild, &app).await;
            Ok(ServerSettingsExtraOutcome::Commands { app, result })
        }
        ServerSettingsExtraAction::SetCommand {
            app,
            command,
            overwrites,
        } => manage::set_command(discord, guild, app, command, overwrites).await,
        ServerSettingsExtraAction::DeleteWebhook { id } => discord
            .delete_webhook(&id)
            .await
            .map(|()| ServerSettingsExtraOutcome::WebhookDeleted(id)),
        ServerSettingsExtraAction::CreateTemplate { name, description } => discord
            .create_guild_template(guild, &name, &description)
            .await
            .map(|created| ServerSettingsExtraOutcome::TemplateChanged(Some(template(created)))),
        ServerSettingsExtraAction::SyncTemplate { code } => discord
            .sync_guild_template(guild, &code)
            .await
            .map(|synced| ServerSettingsExtraOutcome::TemplateChanged(Some(template(synced)))),
        ServerSettingsExtraAction::DeleteTemplate { code } => discord
            .delete_guild_template(guild, &code)
            .await
            .map(|()| ServerSettingsExtraOutcome::TemplateChanged(None)),
        ServerSettingsExtraAction::EnableAutoMod { id, on } => {
            managing::enable_rule(discord, guild, &id, on)
                .await
                .map(|rule| ServerSettingsExtraOutcome::AutoModChanged(Box::new(rule)))
        }
        ServerSettingsExtraAction::DeleteAutoMod { id } => discord
            .stepping_up(|| discord.delete_automod_rule(guild, &id))
            .await
            .map(|()| ServerSettingsExtraOutcome::AutoModDeleted(id)),
    }
    .map_err(|error| {
        tracing::warn!(
            error = format!("{error:#}"),
            "server settings action failed"
        );
        format!("Discord refused the change: {error}")
    });
    let _ = events.send(Event::Server(ServerEvent::ServerSettingsExtraDone {
        server,
        result,
    }));
}

/// Someone Discord names beside a webhook or an app, by username.
fn person(user: icebreak_discord_proto::server_settings::BannedUser) -> RoleMember {
    RoleMember {
        id: user.id,
        name: user.username,
        username: None,
        avatar: user.avatar,
    }
}

pub(super) fn webhook(value: icebreak_discord_proto::server_settings::Webhook) -> ServerWebhook {
    ServerWebhook {
        id: value.id,
        kind: value.kind,
        channel_id: value.channel_id,
        name: value.name,
        token: value.token,
        avatar: value.avatar,
        user: value.user.map(person),
        source: value.source,
    }
}

pub(super) fn integration(
    value: icebreak_discord_proto::server_settings::Integration,
) -> ServerIntegration {
    ServerIntegration {
        id: value.id,
        name: value.name,
        kind: value.kind,
        enabled: value.enabled,
        account_name: value.account_name,
        icon: value.icon,
        description: value.description,
        user: value.user.map(person),
        bot: value.bot,
        verified: value.verified,
        scopes: value.scopes,
        role: value.role,
        subscribers: value.subscribers,
        account: value.account,
        rules: value.expiry.map(|(kick, grace_days)| ServiceRules {
            kick,
            grace_days,
            emoticons: value.emoticons,
        }),
        synced: value.synced,
    }
}

pub(super) fn template(
    value: icebreak_discord_proto::server_settings::GuildTemplate,
) -> ServerTemplate {
    ServerTemplate {
        code: value.code,
        name: value.name,
        description: value.description,
        usage_count: value.usage_count,
        creator_name: value.creator_name,
        is_dirty: value.is_dirty,
    }
}
