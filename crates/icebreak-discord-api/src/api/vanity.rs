use super::*;

impl Api {
    /// Changes a server's custom invite link, or clears it with `None`; it
    /// takes Manage Server and Create Invite. GUILD_UPDATE follows.
    pub async fn modify_vanity(&self, guild: &str, code: Option<&str>) -> Result<Value> {
        let path = format!("/guilds/{guild}/vanity-url");
        let body = json!({ "code": code });
        self.json(with_json(self.request(Method::PATCH, &path), &body))
            .await
    }
}
