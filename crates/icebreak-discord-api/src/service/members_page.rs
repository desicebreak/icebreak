//! What Members in a server's settings does to several members at once, a
//! batch as large as Discord takes at a time.

use super::*;

/// The most members Discord bans at once, and gives a role at once.
const BAN_BATCH: usize = 200;
const ROLE_BATCH: usize = 30;

/// The feature that lists Members over the channels of a server that isn't
/// a Community one.
const MEMBERS_IN_CHANNELS: &str = "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY";

impl Discord {
    /// How many members a prune would kick.
    pub async fn prune_count(&self, guild: &str, days: u8, roles: &[String]) -> Result<u64> {
        let found = self.api.prune_count(guild, days, roles).await?;
        found["pruned"]
            .as_u64()
            .ok_or_else(|| anyhow!("Discord didn't say how many"))
    }

    /// Prunes, giving how many went when Discord says.
    pub async fn prune(&self, guild: &str, days: u8, roles: &[String]) -> Result<Option<u64>> {
        Ok(self.api.prune(guild, days, roles).await?["pruned"].as_u64())
    }

    pub async fn bulk_ban(
        &self,
        guild: &str,
        users: &[String],
        delete_seconds: u32,
        reason: &str,
    ) -> Result<()> {
        for users in users.chunks(BAN_BATCH) {
            self.api
                .bulk_ban(guild, users, delete_seconds, reason)
                .await?;
        }
        Ok(())
    }

    /// Gives a role to any number of members.
    pub async fn give_role(&self, guild: &str, role: &str, users: &[String]) -> Result<()> {
        for users in users.chunks(ROLE_BATCH) {
            self.api.add_role_members(guild, role, users).await?;
        }
        Ok(())
    }

    /// Lists Members over the server's channels, or stops: a feature among
    /// the server's others, which are sent back as they now are.
    pub async fn show_members_in_channels(
        &self,
        guild: &str,
        on: bool,
    ) -> Result<server_settings::GuildSettings> {
        let mut features = self.guild_settings(guild).await?.features;
        features.retain(|feature| feature != MEMBERS_IN_CHANNELS);
        if on {
            features.push(MEMBERS_IN_CHANNELS.to_owned());
        }
        self.save_guild_settings(guild, &serde_json::json!({ "features": features }))
            .await
    }

    pub async fn delete_integration(&self, guild: &str, integration: &str) -> Result<()> {
        self.api.delete_integration(guild, integration).await
    }
}
