//! How much this account uses each channel, which the sidebar's Suggested
//! section goes by: Discord's affinity scores, asked for as it connects.

use std::collections::HashMap;

use icebreak_discord_api::service::Affinities;
use serde_json::Value;

use super::*;

/// Asks for the scores. Without them nothing is suggested, which is no error
/// worth showing.
pub(super) fn ask(discord: &Discord, events: &UnboundedSender<Event>) {
    let (discord, events) = (discord.clone(), events.clone());
    tokio::spawn(async move {
        match discord.affinities(Affinities::Channels).await {
            Ok(answer) => {
                let scores = scores(&answer);
                let _ = events.send(Event::Server(ServerEvent::ChannelScores(scores)));
            }
            Err(error) => tracing::warn!(%error, "no channel affinities"),
        }
    });
}

fn scores(answer: &Value) -> HashMap<String, f32> {
    let entries = answer["channel_affinities"].as_array();
    entries
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let channel = entry["channel_id"].as_str()?.to_owned();
            Some((channel, entry["affinity"].as_f64()? as f32))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn scores_are_read_by_channel_and_broken_ones_left_out() {
        let scores = super::scores(&serde_json::json!({"channel_affinities": [
            {"channel_id": "5", "affinity": 0.5},
            {"channel_id": "6"},
            {"affinity": 1.0},
        ]}));
        assert_eq!(scores, [("5".to_owned(), 0.5)].into());
        assert!(super::scores(&serde_json::json!({})).is_empty());
    }
}
