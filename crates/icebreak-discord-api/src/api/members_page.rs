//! What Members in a server's settings does to several members at once, and
//! removing an integration.

use super::*;

impl Api {
    /// How many members a prune would kick: those not seen for `days` with
    /// no role, or only some of `roles` (`GET /guilds/{id}/prune`).
    pub async fn prune_count(&self, guild: &str, days: u8, roles: &[String]) -> Result<Value> {
        let mut path = format!("/guilds/{guild}/prune?days={days}");
        for role in roles {
            let _ = write!(path, "&include_roles={}", encode(role));
        }
        self.json(self.request(Method::GET, &path)).await
    }

    /// Kicks the members [`Self::prune_count`] counts
    /// (`POST /guilds/{id}/prune`). Discord answers with how many without
    /// waiting for them all to go, which GUILD_MEMBER_REMOVEs tell.
    pub async fn prune(&self, guild: &str, days: u8, roles: &[String]) -> Result<Value> {
        let path = format!("/guilds/{guild}/prune");
        let body = json!({
            "days": days,
            "include_roles": roles,
            "compute_prune_count": false,
        });
        self.json(with_json(self.request(Method::POST, &path), &body))
            .await
    }

    /// Bans up to 200 members at once, deleting what they wrote in the last
    /// `delete_seconds` (`POST /guilds/{id}/bulk-ban/v2`). It takes Ban
    /// Members and Manage Server.
    pub async fn bulk_ban(
        &self,
        guild: &str,
        users: &[String],
        delete_seconds: u32,
        reason: &str,
    ) -> Result<()> {
        let path = format!("/guilds/{guild}/bulk-ban/v2");
        let body = json!({
            "user_ids": users,
            "delete_message_seconds": delete_seconds.min(MAX_BAN_DELETE),
        });
        let request = with_json(self.request(Method::POST, &path), &body);
        self.empty(audit_reason(request, reason)).await
    }

    /// Removes an app or a service from a server, its bot and webhooks with
    /// it (`DELETE /guilds/{id}/integrations/{id}`).
    pub async fn delete_integration(&self, guild: &str, integration: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/integrations/{integration}");
        self.empty(self.request(Method::DELETE, &path)).await
    }
}
