use super::*;

/// What Discord's client sends for a change to Engagement or Boost Perks,
/// for `PATCH /guilds/{id}`: only what changed.
pub(super) fn guild_body(change: &ServerSettingsChange) -> Value {
    let mut body = Map::new();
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
    Value::Object(body)
}

/// What Discord's client sends for a change to a server's profile, for
/// `PATCH /guilds/{id}/profile`: only what changed.
pub(super) fn profile_body(change: &ServerSettingsChange) -> Value {
    let mut body = Map::new();
    let ServerSettingsChange::Profile {
        name,
        description,
        icon,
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
    let (hooks, apps) = tokio::join!(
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
    );
    Ok(ServerSettingsPage::Integrations {
        webhooks: hooks?.map(|list| list.into_iter().map(webhook).collect()),
        integrations: apps?.map(|list| list.into_iter().map(integration).collect()),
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

pub(super) fn webhook(value: icebreak_discord_proto::server_settings::Webhook) -> ServerWebhook {
    ServerWebhook {
        id: value.id,
        kind: value.kind,
        channel_id: value.channel_id,
        name: value.name,
        token: value.token,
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
