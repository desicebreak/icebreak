//! When a search for a game asks Discord, and what's kept of its answers, as
//! Discord's web client does it: the client is the only source for the
//! request, which docs.discord.food doesn't have.

use std::time::{Duration, Instant};

use icebreak_discord_proto::server_settings::ServerGame;

/// The wait for more typing between two requests, and the longest typing on
/// holds one back.
const PAUSE: Duration = Duration::from_millis(200);
const LONGEST: Duration = Duration::from_millis(500);
/// How many answers are kept, and how long; and how long a query that failed
/// isn't asked again.
const KEPT: usize = 100;
const KEPT_FOR: Duration = Duration::from_secs(60 * 60);
const FAILED_FOR: Duration = Duration::from_secs(60);
/// The longest query.
const LIMIT: usize = 100;
/// From how many characters on an empty answer speaks for longer names too.
const TELLS: usize = 7;

/// A query as it's asked and kept: lowercase, with spaces for `_`; none when
/// it asks nothing.
pub(super) fn normal(query: &str) -> Option<String> {
    let query = query.trim().to_lowercase().replace('_', " ");
    let query: String = query.chars().take(LIMIT).collect();
    (!query.is_empty()).then_some(query)
}

struct Answer {
    query: String,
    at: Instant,
    games: Vec<ServerGame>,
}

/// The searches of one account.
#[derive(Default)]
pub(super) struct GameSearch {
    /// The newest search's number.
    search: u64,
    typed: Option<Instant>,
    asked: Option<Instant>,
    /// Oldest first.
    answers: Vec<Answer>,
    failed: Option<(String, Instant)>,
}

impl GameSearch {
    /// Numbers a search typed at `now`, with how long it waits before it's
    /// asked: not at all after a pause, or once others held back too long.
    pub fn typed(&mut self, now: Instant) -> (u64, Duration) {
        self.search += 1;
        let since = |then: Option<Instant>| then.map(|then| now.duration_since(then));
        let paused = since(self.typed.replace(now)).is_none_or(|since| since >= PAUSE);
        let left = since(self.asked).map_or(Duration::ZERO, |since| LONGEST.saturating_sub(since));
        (
            self.search,
            if paused {
                Duration::ZERO
            } else {
                PAUSE.min(left)
            },
        )
    }

    pub fn is_newest(&self, search: u64) -> bool {
        self.search == search
    }

    /// Notes that one is asked now.
    pub fn asks(&mut self, now: Instant) {
        self.asked = Some(now);
    }

    fn answer(&self, query: &str, now: Instant) -> Option<&[ServerGame]> {
        self.answers
            .iter()
            .find(|kept| kept.query == query && now.duration_since(kept.at) < KEPT_FOR)
            .map(|kept| kept.games.as_slice())
    }

    /// The answer kept for the query itself. One a shorter query's empty
    /// answer speaks for is empty too.
    pub fn kept(&self, query: &str, now: Instant) -> Option<&[ServerGame]> {
        if let Some(games) = self.answer(query, now) {
            return Some(games);
        }
        let (length, games) = self.before(query, now)?;
        (games.is_empty() && length >= TELLS).then_some(games)
    }

    /// The answer kept for the longest shorter query, and that one's length.
    pub fn before(&self, query: &str, now: Instant) -> Option<(usize, &[ServerGame])> {
        let ends: Vec<usize> = query.char_indices().map(|(at, _)| at).skip(1).collect();
        let found = ends.iter().enumerate().rev();
        found
            .filter_map(|(at, end)| Some((at + 1, self.answer(&query[..*end], now)?)))
            .next()
    }

    pub fn keep(&mut self, query: &str, games: Vec<ServerGame>, now: Instant) {
        self.answers.retain(|kept| kept.query != query);
        if self.answers.len() >= KEPT {
            self.answers.remove(0);
        }
        self.answers.push(Answer {
            query: query.to_owned(),
            at: now,
            games,
        });
    }

    pub fn fail(&mut self, query: &str, now: Instant) {
        self.failed = Some((query.to_owned(), now));
    }

    /// Whether the query failed just now.
    pub fn failed(&self, query: &str, now: Instant) -> bool {
        self.failed
            .as_ref()
            .is_some_and(|(failed, at)| failed == query && now.duration_since(*at) < FAILED_FOR)
    }
}

/// `first` with what `second` has more, each game once, in place: a list
/// being read grows at its end and never moves.
pub(super) fn joined(mut first: Vec<ServerGame>, second: &[ServerGame]) -> Vec<ServerGame> {
    for game in second {
        if !first.iter().any(|known| known.id == game.id) {
            first.push(game.clone());
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str) -> ServerGame {
        ServerGame {
            id: id.into(),
            name: format!("Game {id}"),
            cover: None,
        }
    }

    #[test]
    fn a_query_is_asked_as_discords_client_writes_it() {
        assert_eq!(normal("  Mini_Metro ").as_deref(), Some("mini metro"));
        assert_eq!(normal(" \t"), None);
        assert_eq!(normal(&"é".repeat(120)).unwrap().chars().count(), LIMIT);
    }

    #[test]
    fn the_first_goes_at_once_and_typing_holds_the_rest_back_only_so_long() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut search = GameSearch::default();
        assert_eq!(search.typed(at(0)), (1, Duration::ZERO));
        search.asks(at(0));
        assert_eq!(search.typed(at(100)), (2, PAUSE));
        assert_eq!(search.typed(at(250)), (3, PAUSE));
        assert!(search.is_newest(3) && !search.is_newest(2));
        assert_eq!(search.typed(at(400)).1, Duration::from_millis(100));
        assert_eq!(search.typed(at(550)).1, Duration::ZERO, "held long enough");
        search.asks(at(550));
        assert_eq!(search.typed(at(800)).1, Duration::ZERO, "after a pause");
    }

    #[test]
    fn answers_are_kept_an_hour_and_a_hundred_at_most() {
        let now = Instant::now();
        let mut search = GameSearch::default();
        search.keep("min", vec![game("1")], now);
        assert_eq!(search.kept("min", now).unwrap(), [game("1")]);
        assert!(search.kept("mine", now).is_none());
        let (length, games) = search.before("mines", now).unwrap();
        assert_eq!((length, games), (3, [game("1")].as_slice()));
        assert!(search.kept("min", now + KEPT_FOR).is_none());
        for at in 0..KEPT {
            search.keep(&format!("q{at}"), vec![], now);
        }
        assert!(search.kept("min", now).is_none(), "the oldest went");
        assert!(search.kept("q0", now).is_some());
    }

    #[test]
    fn a_long_enough_query_with_no_games_speaks_for_longer_ones() {
        let now = Instant::now();
        let mut search = GameSearch::default();
        search.keep("abcdef", vec![], now);
        assert!(search.kept("abcdefgh", now).is_none(), "six are too few");
        search.keep("abcdefg", vec![], now);
        assert!(search.kept("abcdefgh", now).unwrap().is_empty());
        // The longest known one counts.
        search.keep("abcdefgh", vec![game("1")], now);
        assert!(search.kept("abcdefghi", now).is_none());
    }

    #[test]
    fn a_failed_query_rests_a_minute_and_a_list_grows_only_at_its_end() {
        let now = Instant::now();
        let mut search = GameSearch::default();
        search.fail("min", now);
        assert!(search.failed("min", now) && !search.failed("mine", now));
        assert!(!search.failed("min", now + FAILED_FOR));
        let list = joined(vec![game("2"), game("1")], &[game("3"), game("1")]);
        let ids: Vec<_> = list.iter().map(|game| game.id.as_str()).collect();
        assert_eq!(ids, ["2", "1", "3"]);
    }
}
