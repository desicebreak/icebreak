//! What Manage on Integrations asks: a server's Twitch and YouTube
//! integrations, and who may use an app's commands.

use super::*;

impl Api {
    /// Connects an account on Twitch or YouTube, `id` of this account's
    /// linked ones, to a server (`POST /guilds/{id}/integrations`).
    pub async fn create_integration(&self, guild: &str, kind: &str, id: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/integrations");
        let body = json!({ "type": kind, "id": id });
        self.empty(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Has Discord count the subscribers again
    /// (`POST /guilds/{id}/integrations/{id}/sync`).
    pub async fn sync_integration(&self, guild: &str, integration: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/integrations/{integration}/sync");
        self.empty(self.request(Method::POST, &path)).await
    }

    /// Changes `expire_behavior`, `expire_grace_period` or
    /// `enable_emoticons` (`PATCH /guilds/{id}/integrations/{id}`).
    pub async fn modify_integration(
        &self,
        guild: &str,
        integration: &str,
        body: &Value,
    ) -> Result<()> {
        let path = format!("/guilds/{guild}/integrations/{integration}");
        self.empty(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// Who may use an app's commands in a server, for each command that
    /// says (`GET /applications/{id}/guilds/{id}/commands/permissions`).
    pub async fn command_permissions(&self, app: &str, guild: &str) -> Result<Value> {
        let path = format!("/applications/{app}/guilds/{guild}/commands/permissions");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Replaces who may use a command, or under the app's own id all those
    /// without their own (`PUT
    /// /applications/{id}/guilds/{id}/commands/{id}/permissions`).
    pub async fn set_command_permissions(
        &self,
        app: &str,
        guild: &str,
        command: &str,
        permissions: &Value,
    ) -> Result<Value> {
        let path = format!("/applications/{app}/guilds/{guild}/commands/{command}/permissions");
        let body = json!({ "permissions": permissions });
        self.json(with_json(self.request(Method::PUT, &path), &body))
            .await
    }
}
