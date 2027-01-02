//! Server Profile's games and Engagement's widget.

use super::{
    game_search::{GameSearch, joined, normal},
    *,
};
use icebreak_discord_proto::{
    server_settings::{ServerGame, parse_games, parse_top_games},
    widgets::GAMES_AT_ONCE,
};

/// Games without their pictures: an answer has only an icon, which waits for
/// the cover, so that one picture doesn't change into another.
fn bare(games: &[ServerGame]) -> Vec<ServerGame> {
    let named = games.iter().map(|game| ServerGame {
        id: game.id.clone(),
        name: game.name.clone(),
        cover: None,
    });
    named.collect()
}

/// How many games a search finds in the kept list.
const FOUND: usize = 24;

impl Discord {
    /// The games a server's members play most, by application id.
    pub async fn top_games(&self, guild: &str) -> Result<Vec<String>> {
        Ok(parse_top_games(&self.api.top_games(guild).await?))
    }

    /// What games are called, by application id, with their covers.
    pub async fn games(&self, ids: &[String]) -> Result<Vec<ServerGame>> {
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let mut games = Vec::with_capacity(ids.len());
        for ids in ids.chunks(GAMES_AT_ONCE) {
            games.extend(parse_games(&self.api.games(ids).await?));
        }
        Ok(games)
    }

    /// Finds games by name, handing `show` the list as it grows and whether
    /// it's whole: at once those Icebreak knows of, from the list Discord
    /// gives its clients of the games it detects and from a shorter query's
    /// answer; then Discord's own answer under them; then the covers. Typing
    /// on ends it. It fails only when neither list could be had.
    pub async fn search_games(
        &self,
        query: &str,
        show: impl Fn(Vec<ServerGame>, bool),
    ) -> Result<()> {
        let Some(query) = normal(query) else {
            return Ok(());
        };
        let (search, wait) = self.lock_game_search().typed(Instant::now());
        let local = async {
            let local = self.local_games(&query).await;
            let games = {
                let searches = self.lock_game_search();
                if !searches.is_newest(search) {
                    return (vec![], None);
                }
                let before = searches.before(&query, Instant::now());
                let before: Vec<ServerGame> = before
                    .map_or(&[][..], |(_, games)| games)
                    .iter()
                    .filter(|game| game.name.to_lowercase().contains(&query))
                    .cloned()
                    .collect();
                joined(before, local.as_deref().unwrap_or_default())
            };
            show(bare(&games), false);
            (games, local.err())
        };
        let ((first, no_list), answer) =
            tokio::join!(local, self.ask_for_games(&query, search, wait));
        let games = match (answer, no_list) {
            (Ok(answer), _) => joined(first, &answer),
            (Err(error), Some(_)) => return Err(error),
            (Err(error), None) => {
                tracing::info!(%error, "searched only the kept list of games");
                first
            }
        };
        let newest = || self.lock_game_search().is_newest(search);
        if !newest() {
            return Ok(());
        }
        show(bare(&games), true);
        let ids: Vec<String> = games.iter().map(|game| game.id.clone()).collect();
        let known = match ids.is_empty() {
            true => return Ok(()),
            false => self.games(&ids).await.unwrap_or_else(|error| {
                tracing::debug!(%error, "could not fetch games' covers");
                vec![]
            }),
        };
        if newest() {
            let covered = games.into_iter().map(|game| {
                let cover = known.iter().find(|known| known.id == game.id);
                ServerGame {
                    cover: cover.and_then(|known| known.cover.clone()).or(game.cover),
                    ..game
                }
            });
            show(covered.collect(), true);
        }
        Ok(())
    }

    /// Discord's answer to a search, kept or asked for after `wait`; empty
    /// for one typed over by then.
    async fn ask_for_games(
        &self,
        query: &str,
        search: u64,
        wait: Duration,
    ) -> Result<Vec<ServerGame>> {
        if let Some(kept) = self.lock_game_search().kept(query, Instant::now()) {
            return Ok(kept.to_vec());
        }
        tokio::time::sleep(wait).await;
        {
            let mut searches = self.lock_game_search();
            let now = Instant::now();
            if !searches.is_newest(search) {
                return Ok(vec![]);
            }
            anyhow::ensure!(
                !searches.failed(query, now),
                "Discord's search failed just now"
            );
            searches.asks(now);
        }
        let answer = self.api.autocomplete_games(query).await;
        let mut searches = self.lock_game_search();
        match answer {
            Ok(answer) => {
                let games = parse_games(&answer);
                searches.keep(query, games.clone(), Instant::now());
                Ok(games)
            }
            Err(error) => {
                let status = error
                    .downcast_ref::<api::Refused>()
                    .map(|refused| refused.0);
                if status.is_some_and(|status| {
                    status == 429 || (status.is_server_error() && status != 503)
                }) {
                    searches.fail(query, Instant::now());
                }
                Err(error)
            }
        }
    }

    /// The games in the kept list of detectable ones whose name has `query`.
    async fn local_games(&self, query: &str) -> Result<Vec<ServerGame>> {
        let found = crate::game_detection::find_games(&self.api, query, FOUND).await?;
        let found = found.into_iter().map(|(id, name)| ServerGame {
            id: id.to_string(),
            name,
            cover: None,
        });
        Ok(found.collect())
    }

    fn lock_game_search(&self) -> std::sync::MutexGuard<'_, GameSearch> {
        self.game_search
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Changes a server's widget with `body`'s fields, giving whether it's
    /// on and the channel its invite leads to.
    pub async fn save_widget(&self, guild: &str, body: &Value) -> Result<(bool, Option<String>)> {
        let widget = self.api.modify_widget(guild, body).await?;
        Ok((
            widget["enabled"].as_bool().unwrap_or_default(),
            widget["channel_id"].as_str().map(str::to_owned),
        ))
    }
}
