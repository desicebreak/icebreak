use super::*;

impl Discord {
    /// A server's tag, for its settings' Server Tag page.
    pub async fn guild_tag(&self, guild: &str) -> Result<server_settings::TagProfile> {
        let profile = self.api.server_profile(guild).await?;
        Ok(server_settings::parse_tag(guild, &profile))
    }

    /// Changes a server's tag with `body`'s fields, giving it as it now
    /// stands; GUILD_UPDATE follows.
    pub async fn save_guild_tag(
        &self,
        guild: &str,
        body: &Value,
    ) -> Result<server_settings::TagProfile> {
        let profile = self.api.modify_server_profile(guild, body).await?;
        Ok(server_settings::parse_tag(guild, &profile))
    }

    /// Changes or clears a server's custom invite link.
    pub async fn save_vanity(&self, guild: &str, code: Option<&str>) -> Result<()> {
        self.api.modify_vanity(guild, code).await.map(drop)
    }
}
