//! Places to go, searched as Discord's clients search them: where a
//! message may be forwarded, in the order Discord's Forward To dialog lists
//! them, and where the quick switcher goes. With nothing searched for,
//! Forward To lists those chosen, and both then list the conversations
//! opened lately, then those this account uses most as Discord's clients
//! count it, fifteen at most, without the message's own conversation or the
//! one open. A search ranks every place by how well its name matches,
//! raised by how much it's used, and ties by name. A Matrix message's
//! Forward To lists its rooms as the sidebar does, those whose name holds
//! the search.

#[cfg(test)]
use icebreak_app_state::PlacesUsed;
#[cfg(test)]
use icebreak_app_state::state::place_search::DAY_MS;
#[cfg(test)]
use icebreak_app_state::state::place_search::SAMPLES;
#[cfg(test)]
use icebreak_app_state::state::place_search::frecency;
#[cfg(test)]
use icebreak_app_state::state::place_search::name_score;
#[cfg(test)]
use icebreak_app_state::state::place_search::person_score;
use icebreak_app_state::{Application, Effect};
#[cfg(test)]
use icebreak_model::chat::PlaceUses;
use icebreak_protocol::chat::{Command, ExpressionCommand};

#[doc(hidden)]
pub trait PlaceSearchActions {
    /// Asks for Discord's counts of the places this account uses, the first
    /// time they rank places.
    fn ask_places_used(&mut self) -> Vec<Effect>;
}

impl PlaceSearchActions for Application {
    fn ask_places_used(&mut self) -> Vec<Effect> {
        if self.state.preview || !self.state.places_used.ask() {
            return vec![];
        }
        vec![Effect::Backend(Command::Expressions(
            ExpressionCommand::PlacesUsed,
        ))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    #[test]
    fn frecency_weighs_uses_by_age_as_discord_does() {
        let uses = |total, days: &[u64]| PlaceUses {
            total,
            recent: days
                .iter()
                .rev()
                .map(|days| NOW - days * DAY_MS as u64)
                .collect(),
        };
        assert_eq!(frecency(&uses(1, &[0]), NOW), 100);
        // Ten uses, five today and five a week or more ago, of twenty.
        let mixed = uses(20, &[0, 0, 0, 0, 0, 7, 8, 9, 30, 90]);
        assert_eq!(frecency(&mixed, NOW), (20 * 550u32).div_ceil(10));
        assert_eq!(
            frecency(&uses(4, &[1, 3, 5]), NOW),
            (4 * 150u32).div_ceil(3)
        );
        assert_eq!(frecency(&uses(3, &[]), NOW), 0);
    }

    #[test]
    fn tracking_keeps_the_latest_uses() {
        let mut places = PlacesUsed::default();
        for at in 0..12 {
            places.visit("discord:1:2", NOW + at);
        }
        let uses = &places.uses["2"];
        assert_eq!(uses.total, 12);
        assert_eq!(uses.recent, (2..12).map(|at| NOW + at).collect::<Vec<_>>());
        // Counts that come replace the old, with this session's added again.
        places.came(Ok(vec![(
            "2".into(),
            PlaceUses {
                total: 40,
                recent: vec![NOW - 1],
            },
        )]));
        assert_eq!(places.uses["2"].total, 52);
        assert_eq!(places.uses["2"].recent.len(), SAMPLES);
        assert_eq!(places.visited, ["discord:1:2"]);
    }

    #[test]
    fn names_score_as_discords_search_does() {
        assert_eq!(name_score("general", "general"), 10);
        assert_eq!(name_score("general-chat", "general chat"), 10);
        assert_eq!(name_score("general", "gen"), 7);
        assert_eq!(name_score("off-topic", "topic"), 5);
        assert_eq!(name_score("weekend plans", "plans week"), 3);
        assert_eq!(name_score("general", "gnl"), 1);
        assert_eq!(name_score("general", "xyz"), 0);
        assert_eq!(person_score("bob", "bo"), 10);
        assert_eq!(person_score("bob", "bb"), 1);
        assert_eq!(person_score("bob", "x"), 0);
    }
}
