use super::*;

impl Api {
    /// The server's most used custom emoji, as the emoji picker's "Top
    /// Emojis" asks for them: `{"items": [{"emoji_id", "emoji_rank"}]}`.
    pub async fn top_emojis(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/top-emojis");
        self.json(self.request(Method::GET, &path)).await
    }
}
