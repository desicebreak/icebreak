//! Manage on Integrations: Twitch's and YouTube's rules for subscribers, and
//! who may use an app's commands.

use super::*;
use icebreak_protocol::chat::{
    AppCommand, CommandOverwrite, CommandRules, CommandScope, LinkedAccount, ServiceRules,
};
use serde_json::json;

/// This account's Twitch and YouTube accounts; none when Discord doesn't
/// say, as the page does without them.
pub(super) async fn accounts(discord: &Discord) -> Vec<LinkedAccount> {
    let accounts = discord.service_accounts().await.unwrap_or_else(|error| {
        tracing::info!(
            error = format!("{error:#}"),
            "could not fetch linked accounts"
        );
        vec![]
    });
    accounts
        .into_iter()
        .map(|account| LinkedAccount {
            id: account.id,
            kind: account.kind,
            name: account.name,
            ..LinkedAccount::default()
        })
        .collect()
}

/// The server's integrations once `change` went through.
pub(super) async fn changed(
    discord: &Discord,
    guild: &str,
    change: impl Future<Output = anyhow::Result<()>>,
) -> anyhow::Result<ServerSettingsExtraOutcome> {
    change.await?;
    let list = discord.guild_integrations(guild).await?;
    Ok(ServerSettingsExtraOutcome::Integrations(
        list.into_iter().map(bodies::integration).collect(),
    ))
}

pub(super) async fn modify(
    discord: &Discord,
    guild: &str,
    id: &str,
    rules: ServiceRules,
) -> anyhow::Result<()> {
    let expiry = (rules.kick, rules.grace_days);
    discord
        .modify_service(guild, id, expiry, rules.emoticons)
        .await
}

pub(super) async fn commands(
    discord: &Discord,
    guild: &str,
    app: &str,
) -> Result<CommandRules, String> {
    let (commands, permissions) = discord.app_commands(guild, app).await.map_err(|error| {
        tracing::info!(
            error = format!("{error:#}"),
            "could not fetch an app's commands"
        );
        format!("Discord didn't send its commands: {error}")
    })?;
    Ok(CommandRules {
        commands: commands
            .into_iter()
            .map(|(id, kind, name)| AppCommand {
                id,
                name: if kind == 1 { format!("/{name}") } else { name },
            })
            .collect(),
        overwrites: permissions
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|one| Some((one["id"].as_str()?.to_owned(), overwrites(one))))
            .collect(),
    })
}

fn overwrites(command: &Value) -> Vec<CommandOverwrite> {
    command["permissions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| {
            Some(CommandOverwrite {
                id: one["id"].as_str()?.to_owned(),
                scope: match one["type"].as_u64()? {
                    1 => CommandScope::Role,
                    2 => CommandScope::User,
                    3 => CommandScope::Channel,
                    _ => return None,
                },
                allow: one["permission"].as_bool()?,
            })
        })
        .collect()
}

pub(super) async fn set_command(
    discord: &Discord,
    guild: &str,
    app: String,
    command: String,
    wanted: Vec<CommandOverwrite>,
) -> anyhow::Result<ServerSettingsExtraOutcome> {
    let body = wanted
        .iter()
        .map(|one| {
            json!({
                "id": one.id,
                "type": match one.scope {
                    CommandScope::Role => 1,
                    CommandScope::User => 2,
                    CommandScope::Channel => 3,
                },
                "permission": one.allow,
            })
        })
        .collect();
    let set = discord
        .set_command_permissions(guild, &app, &command, &Value::Array(body))
        .await?;
    Ok(ServerSettingsExtraOutcome::CommandSet {
        app,
        command,
        overwrites: overwrites(&set),
    })
}
