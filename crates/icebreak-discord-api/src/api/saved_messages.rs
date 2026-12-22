//! The saved messages: For Later's bookmarks and reminders.

use super::*;

impl Api {
    /// The account's saved messages, each a saved message object; see "List
    /// Saved Messages" in <https://docs.discord.food/resources/user>.
    pub async fn saved_messages(&self) -> Result<Vec<Value>> {
        let request = self.request(Method::GET, "/users/@me/saved-messages");
        match self.json(request).await?["results"].take() {
            Value::Array(items) => Ok(items),
            _ => bail!("could not understand Discord's answer"),
        }
    }

    /// Saves a message, as a bookmark or with `due_at` a reminder; an
    /// already saved one takes the new `due_at`. Gives back the saved
    /// message.
    pub async fn save_message(
        &self,
        channel: &str,
        message: &str,
        due_at: Option<&str>,
    ) -> Result<Value> {
        let path = format!("/users/@me/saved-messages/{channel}/{message}");
        self.json(with_json(
            self.request(Method::PUT, &path),
            &json!({ "due_at": due_at }),
        ))
        .await
    }

    pub async fn unsave_message(&self, channel: &str, message: &str) -> Result<()> {
        let path = format!("/users/@me/saved-messages/{channel}/{message}");
        self.empty(self.request(Method::DELETE, &path)).await
    }
}
