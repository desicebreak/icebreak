//! A server's AutoMod rules, rules form and Server Discovery requirements.

use super::*;

impl Api {
    /// A server's AutoMod rules
    /// (<https://docs.discord.food/resources/auto-moderation>); each of
    /// these takes Manage Server.
    pub async fn automod_rules(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/auto-moderation/rules");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Makes an AutoMod rule, which Discord answers with.
    pub async fn create_automod_rule(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/auto-moderation/rules");
        self.json(with_json(self.request(Method::POST, &path), body))
            .await
    }

    /// Changes `body`'s fields of an AutoMod rule, which Discord answers
    /// with.
    pub async fn modify_automod_rule(
        &self,
        guild: &str,
        rule: &str,
        body: &Value,
    ) -> Result<Value> {
        let path = format!("/guilds/{guild}/auto-moderation/rules/{rule}");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    pub async fn delete_automod_rule(&self, guild: &str, rule: &str) -> Result<()> {
        let path = format!("/guilds/{guild}/auto-moderation/rules/{rule}");
        self.empty(self.request(Method::DELETE, &path)).await
    }

    /// Changes a server's rules form: `enabled`, `form_fields` and
    /// `description`. It takes Manage Server.
    pub async fn modify_member_verification(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/member-verification");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }

    /// What Server Discovery asks of a server, and whether it has it.
    pub async fn discovery_requirements(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/discovery-requirements");
        self.json(self.request(Method::GET, &path)).await
    }
}
