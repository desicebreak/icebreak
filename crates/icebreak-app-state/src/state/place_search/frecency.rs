//! Frecency tracking and usage ranking for places, emoji and stickers.

use super::super::PlacesUsed;
use super::{DAY_MS, FREQUENT, FREQUENT_EMOJIS, SAMPLES};
use icebreak_model::{chat::PlaceUses, ids};
use std::collections::HashMap;

impl PlacesUsed {
    /// Asks for Discord's counts once, the first time a Discord message is
    /// forwarded or the quick switcher opens.
    pub fn ask(&mut self) -> bool {
        let ask = !self.fresh && !self.asked;
        self.asked |= ask;
        ask
    }

    /// Counts a conversation opened at `now`: any as opened lately, and a
    /// Discord one for Discord's counts too.
    pub fn visit(&mut self, room: &str, now: u64) {
        self.visited.retain(|id| id != room);
        self.visited.insert(0, room.to_owned());
        self.visited.truncate(super::VISITED_KEPT);
        self.changes += 1;
        let Some((_, channel)) = ids::split_room(room) else {
            return;
        };
        self.pending.push((channel.to_owned(), now));
        track(&mut self.uses, channel, now);
    }

    /// Takes Discord's counts in place of the old, with this session's uses
    /// added again, as Discord's client does until it saves its own.
    pub fn came(&mut self, result: Result<Vec<(String, PlaceUses)>, String>) {
        self.asked = false;
        match result {
            Ok(places) => {
                self.fresh = true;
                self.changes += 1;
                self.uses = places.into_iter().collect();
                for (id, at) in &self.pending {
                    track(&mut self.uses, id, *at);
                }
            }
            Err(error) => tracing::debug!(%error, "could not fetch the places used"),
        }
    }

    /// Counts the changes to what ranks places, so a client can tell when
    /// its list of them is out of date.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The most used places' frecency at `now`, as Discord's client works it
    /// out, by channel id; and the highest.
    pub fn frequent(&self, now: u64) -> (HashMap<&str, u32>, u32) {
        let mut ranked: Vec<(&str, u32)> = self
            .uses
            .iter()
            .map(|(id, uses)| (id.as_str(), frecency(uses, now)))
            .filter(|(_, frecency)| *frecency > 0)
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        ranked.truncate(FREQUENT);
        let highest = ranked.first().map_or(0, |(_, frecency)| *frecency);
        (ranked.into_iter().collect(), highest)
    }
}

/// Adds a use of `id` at `at`, keeping the latest [`SAMPLES`].
pub fn track(uses: &mut HashMap<String, PlaceUses>, id: &str, at: u64) {
    let place = uses.entry(id.to_owned()).or_default();
    place.total += 1;
    let after = place.recent.partition_point(|used| *used <= at);
    place.recent.insert(after, at);
    let over = place.recent.len().saturating_sub(SAMPLES);
    place.recent.drain(..over);
}

/// What a use counts for by its age, as Discord's client weighs it.
pub fn weight(days: i64) -> u32 {
    match days {
        0 => 100,
        1 => 70,
        2..=3 => 50,
        4..=6 => 30,
        7.. => 10,
        _ => 1,
    }
}

/// A place's frecency: its uses in all, scaled by how recent the latest were;
/// none for a place not used lately.
pub fn frecency(uses: &PlaceUses, now: u64) -> u32 {
    frecency_by(weight, uses, now)
}

pub fn frecency_by(weight: fn(i64) -> u32, uses: &PlaceUses, now: u64) -> u32 {
    let score: u32 = uses
        .recent
        .iter()
        .take(SAMPLES)
        .map(|at| weight((now as i64 - *at as i64) / DAY_MS))
        .sum();
    if score == 0 {
        return 0;
    }
    (u64::from(uses.total) * u64::from(score)).div_ceil(uses.recent.len() as u64) as u32
}

/// What a use of an emoji counts for by its age: Discord's client weighs
/// these otherwise than places.
pub fn emoji_weight(days: i64) -> u32 {
    match days {
        ..=3 => 100,
        4..=15 => 70,
        16..=30 => 50,
        31..=45 => 30,
        46..=80 => 10,
        _ => 1,
    }
}

/// `used`'s emoji as Discord's client ranks them, the most used lately first,
/// and as many as it keeps.
pub fn rank_emojis(used: Vec<(String, PlaceUses)>, now: u64) -> Vec<String> {
    let mut ranked = rank_used(used, now);
    ranked.truncate(FREQUENT_EMOJIS);
    ranked
}

/// `used`, the most used lately first, by Discord's client's weights for
/// emoji and stickers alike, those not used lately left out.
pub fn rank_used(used: Vec<(String, PlaceUses)>, now: u64) -> Vec<String> {
    let mut ranked: Vec<(String, u32)> = used
        .into_iter()
        .map(|(name, uses)| {
            let frecency = frecency_by(emoji_weight, &uses, now);
            (name, frecency)
        })
        .filter(|(_, frecency)| *frecency > 0)
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    ranked.into_iter().map(|(name, _)| name).collect()
}

/// Like [`rank_used`], borrowing `used` so callers don't clone it.
pub fn rank_used_slice<'a>(used: &'a [(String, PlaceUses)], now: u64) -> Vec<&'a str> {
    let mut ranked: Vec<(&'a str, u32)> = used
        .iter()
        .map(|(name, uses)| (name.as_str(), frecency_by(emoji_weight, uses, now)))
        .filter(|(_, frecency)| *frecency > 0)
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    ranked.into_iter().map(|(name, _)| name).collect()
}
