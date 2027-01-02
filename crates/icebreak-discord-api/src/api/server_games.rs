//! The games a server's members play, for its settings' Server Profile, and
//! its widget, for Engagement.

use super::*;

impl Api {
    /// Up to 20 of the games a server's members play most:
    /// `{top_games: [{game_application_id, activity_level, activity_score}]}`;
    /// it takes Manage Server.
    pub async fn top_games(&self, guild: &str) -> Result<Value> {
        let path = format!("/guilds/{guild}/top-games");
        self.json(self.request(Method::GET, &path)).await
    }

    /// Games whose name `query` starts or is in, as Discord's web client asks
    /// while a game is typed: `[{id, name, icon: {type, value},
    /// platform_availability}]`. docs.discord.food has no such request. The
    /// client's other groups are `showcase` and `catalog`; its quick switcher
    /// and its mentions of games ask for `default`.
    pub async fn autocomplete_games(&self, query: &str) -> Result<Value> {
        let path = format!(
            "/games/autocomplete?q={}&filter_group=default",
            encode(query)
        );
        self.json(self.request(Method::GET, &path)).await
    }

    /// Changes a server's widget, `{enabled, channel_id}`, giving it as it
    /// now stands; it takes Manage Server.
    pub async fn modify_widget(&self, guild: &str, body: &Value) -> Result<Value> {
        let path = format!("/guilds/{guild}/widget");
        self.json(with_json(self.request(Method::PATCH, &path), body))
            .await
    }
}
