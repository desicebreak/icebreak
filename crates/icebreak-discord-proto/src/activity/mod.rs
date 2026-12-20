//! What someone is doing, from their presence's activities, as their
//! profile shows it: a game, music, a stream or a Hang status, with its
//! pictures and times. A custom status shows on its own line, as
//! [`crate::member_list::activity`] writes it, so it isn't one of these.

use std::borrow::Cow;

use serde_json::Value;

use crate::{client, ready};

mod activity_more;

pub use activity_more::*;
pub use icebreak_model::activity::*;

/// The most activities kept for one person; Discord's profile shows a few.
const MOST: usize = 5;

/// The most Rich Presence buttons an activity has, as Discord shows them.
const BUTTONS: usize = 2;

/// What an application's icon's address starts with until Discord says
/// which picture it is; `icebreak_discord_api::service::Discord::download` asks.
const ICON: &str = "discord-app-icon:";

/// The activities of a presence, but a custom status, in Discord's order.
pub fn activities(activities: &Value) -> Activities {
    activities
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(activity)
        .take(MOST)
        .collect()
}

/// What another of this account's sessions shows: the first active session
/// but `own` of the gateway's list, as READY's `sessions` and
/// SESSIONS_REPLACE give it.
pub fn elsewhere(sessions: &Value, own: Option<&str>) -> Vec<Value> {
    sessions
        .as_array()
        .into_iter()
        .flatten()
        .find(|session| session["active"] == true && session["session_id"].as_str() != own)
        .and_then(|session| session["activities"].as_array())
        .cloned()
        .unwrap_or_default()
}

/// This account's own activities as Discord's client shows them: what this
/// session sends and what another session does, each once, in the order
/// of anyone's, with one game at most.
pub fn own(here: &[Value], elsewhere: &[Value]) -> Activities {
    let rank = |activity: &Value| match activity["type"].as_u64() {
        Some(5) => 3,
        Some(1) => 2,
        Some(0) => 1,
        _ => 0,
    };
    let rich = |activity: &Value| {
        ["details", "party", "secrets", "state"]
            .iter()
            .any(|field| !activity[*field].is_null())
            || !activity["assets"]["large_image"].is_null()
            || !activity["assets"]["small_text"].is_null()
    };
    let mut all: Vec<&Value> = here
        .iter()
        .chain(elsewhere.iter())
        .filter(|activity| activity["type"] != 4)
        .collect();
    all.sort_by_key(|activity| {
        (
            std::cmp::Reverse(rank(activity)),
            std::cmp::Reverse(rich(activity)),
            std::cmp::Reverse(activity["created_at"].as_u64().unwrap_or(0)),
        )
    });
    let mut seen = Vec::new();
    all.retain(|activity| {
        let key = (
            &activity["type"],
            &activity["application_id"],
            &activity["name"],
        );
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    let mut games = 0;
    all.retain(|activity| {
        games += usize::from(activity["type"] == 0);
        activity["type"] != 0 || games == 1
    });
    all.into_iter().filter_map(activity).take(MOST).collect()
}

#[cfg(test)]
mod tests;
