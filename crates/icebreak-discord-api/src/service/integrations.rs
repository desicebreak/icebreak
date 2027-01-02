//! What Manage on Integrations does: see [`crate::api`]'s own.

use super::*;
use icebreak_discord_proto::connected_apps;
use serde_json::{Value, json};

/// An app's command: its id, its kind (1 for a slash command) and its name.
pub type NamedCommand = (String, u64, String);

impl Discord {
    /// This account's Twitch and YouTube accounts that still work.
    pub async fn service_accounts(&self) -> Result<Vec<connected_apps::Connection>> {
        let mut accounts = connected_apps::connections(&self.api.connections().await?);
        accounts.retain(|account| {
            !account.revoked && matches!(account.kind.as_str(), "twitch" | "youtube")
        });
        Ok(accounts)
    }

    pub async fn connect_service(&self, guild: &str, kind: &str, id: &str) -> Result<()> {
        self.api.create_integration(guild, kind, id).await
    }

    pub async fn sync_service(&self, guild: &str, integration: &str) -> Result<()> {
        self.api.sync_integration(guild, integration).await
    }

    /// Sets whether subscribers are kicked once `grace_days` have passed,
    /// and, for Twitch, whether its emoji come too.
    pub async fn modify_service(
        &self,
        guild: &str,
        integration: &str,
        (kick, grace_days): (bool, u8),
        emoticons: Option<bool>,
    ) -> Result<()> {
        let mut body = json!({
            "expire_behavior": u8::from(kick),
            "expire_grace_period": grace_days,
        });
        if let Some(on) = emoticons {
            body["enable_emoticons"] = json!(on);
        }
        self.api.modify_integration(guild, integration, &body).await
    }

    /// The commands an app has in a server, and Discord's list of who may
    /// use them.
    pub async fn app_commands(&self, guild: &str, app: &str) -> Result<(Vec<NamedCommand>, Value)> {
        let resource = format!("guilds/{guild}");
        let (index, permissions) = tokio::try_join!(
            self.api.command_index(&resource),
            self.api.command_permissions(app, guild)
        )?;
        let index =
            index.ok_or_else(|| anyhow!("Discord is still listing the server's commands"))?;
        let commands = index["application_commands"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|command| command["application_id"] == app)
            .filter_map(|command| {
                Some((
                    command["id"].as_str()?.to_owned(),
                    command["type"].as_u64().unwrap_or(1),
                    command["name"].as_str()?.to_owned(),
                ))
            })
            .collect();
        Ok((commands, permissions))
    }

    pub async fn set_command_permissions(
        &self,
        guild: &str,
        app: &str,
        command: &str,
        permissions: &Value,
    ) -> Result<Value> {
        self.api
            .set_command_permissions(app, guild, command, permissions)
            .await
    }
}
