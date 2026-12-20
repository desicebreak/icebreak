use super::*;

pub(in super::super) fn failed(error: &anyhow::Error) -> HostReturn {
    tracing::debug!(
        error = format!("{error:#}"),
        "a plugin's ask of Discord failed"
    );
    HostReturn::Error {
        message: format!("{error:#}"),
    }
}

pub(in super::super) fn listed<T: serde::Serialize>(value: T) -> HostReturn {
    match serde_json::to_value(value) {
        Ok(value) => HostReturn::Ok(value),
        Err(error) => HostReturn::Error {
            message: error.to_string(),
        },
    }
}

/// A plugin's activity as the Discord crate shows one.
pub(crate) fn gateway_activity(
    activity: ActivitySet,
) -> icebreak_discord_api::plugin_activity::PluginActivity {
    icebreak_discord_api::plugin_activity::PluginActivity {
        kind: activity.activity_type().unwrap_or(0),
        name: activity.name.trim().to_owned(),
        details: activity.details,
        state: activity.state,
        start_ms: activity.start_ms,
        end_ms: activity.end_ms,
        application_id: activity.application_id,
        large_image: activity.large_image,
        large_text: activity.large_text,
        small_image: activity.small_image,
        small_text: activity.small_text,
        buttons: activity
            .buttons
            .into_iter()
            .map(|button| (button.label.trim().to_owned(), button.url))
            .collect(),
        url: activity.url,
        party_id: activity.party.as_ref().and_then(|party| party.id.clone()),
        party_size: activity.party.and_then(|party| party.size),
    }
}

pub(super) fn spotify_command(action: SpotifyAction) -> icebreak_discord_api::spotify::Command {
    use icebreak_discord_api::spotify::Command;
    match action {
        SpotifyAction::Now => Command::Now,
        SpotifyAction::Play => Command::Play,
        SpotifyAction::Pause => Command::Pause,
        SpotifyAction::Next => Command::Next,
        SpotifyAction::Previous => Command::Previous,
        SpotifyAction::Seek { position_ms } => Command::Seek(position_ms),
        SpotifyAction::Volume { percent } => Command::Volume(percent),
        SpotifyAction::Shuffle { on } => Command::Shuffle(on),
        SpotifyAction::Repeat { mode } => Command::Repeat(mode),
    }
}

/// The devices Discord lists, read-only, as a plugin is told them.
pub(super) fn sessions_of(answer: &serde_json::Value) -> Vec<SessionView> {
    answer["user_sessions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|session| {
            let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
            Some(SessionView {
                id_hash: session["id_hash"].as_str()?.to_owned(),
                last_used: text(&session["approx_last_used_time"]),
                os: text(&session["client_info"]["os"]),
                platform: text(&session["client_info"]["platform"]),
                location: text(&session["client_info"]["location"]),
            })
        })
        .collect()
}
