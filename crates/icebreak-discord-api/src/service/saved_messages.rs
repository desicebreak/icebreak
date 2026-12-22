//! The saved messages, with their authors learned.

use icebreak_discord_proto::saved::{self, Saved};

use super::*;

impl Discord {
    /// The account's saved messages. Each author is learned in the server of
    /// their message, as recent mentions' are.
    pub async fn saved_messages(&self) -> Result<Vec<Saved>> {
        let values = self.api.saved_messages().await?;
        let mut by_guild: HashMap<String, Vec<serde_json::Value>> = HashMap::new();
        for value in &values {
            let guild = value["save_data"]["guild_id"].as_str().unwrap_or(PRIVATE);
            if value["message"].is_object() {
                by_guild
                    .entry(guild.to_owned())
                    .or_default()
                    .push(value["message"].clone());
            }
        }
        let waits: Vec<_> = by_guild
            .iter()
            .filter_map(|(guild, messages)| self.learn(guild, messages, true).1)
            .collect();
        for arrived in waits {
            let _ = tokio::time::timeout(SEARCH_TIMEOUT, arrived).await;
        }
        Ok(values.iter().filter_map(saved::parse).collect())
    }

    /// Saves the message `message` of `channel`, with `due_ms` as a reminder.
    pub async fn save_message(
        &self,
        channel: &str,
        message: &str,
        due_ms: Option<u64>,
    ) -> Result<Saved> {
        let due = due_ms.and_then(saved::due_at);
        let value = self
            .api
            .save_message(channel, message, due.as_deref())
            .await?;
        saved::parse(&value).context("could not understand Discord's answer")
    }

    pub async fn unsave_message(&self, channel: &str, message: &str) -> Result<()> {
        self.api.unsave_message(channel, message).await
    }
}
