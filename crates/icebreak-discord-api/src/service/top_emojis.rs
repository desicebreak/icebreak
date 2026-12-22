use super::*;

impl Discord {
    /// The ids of the custom emoji used most in `guild`, the most used
    /// first.
    pub async fn top_emojis(&self, guild: &str) -> Result<Vec<String>> {
        let answer = self.api.top_emojis(guild).await?;
        let mut ranked: Vec<(u64, &str)> = answer["items"]
            .as_array()
            .context("Discord listed no top emoji")?
            .iter()
            .filter_map(|item| Some((item["emoji_rank"].as_u64()?, item["emoji_id"].as_str()?)))
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        Ok(ranked.into_iter().map(|(_, id)| id.to_owned()).collect())
    }
}
