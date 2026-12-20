use super::*;
use serde_json::json;

#[test]
fn a_profile_change_sends_only_what_changed() {
    let change = ServerSettingsChange::Profile {
        name: Some("Crew".into()),
        description: None,
        icon: Some(None),
    };
    assert_eq!(profile_body(&change), json!({"name": "Crew", "icon": null}));
}

#[test]
fn a_guild_change_sends_only_what_changed() {
    let change = ServerSettingsChange::Guild {
        system_channel: Some(None),
        system_flags: Some(5),
        default_notifications: None,
        afk_channel: Some(Some("14".into())),
        afk_timeout: None,
        banner: None,
        splash: None,
        progress_bar: Some(true),
        verification_level: Some(2),
        explicit_content_filter: None,
    };
    assert_eq!(
        guild_body(&change),
        json!({"system_channel_id": null, "system_channel_flags": 5,
               "afk_channel_id": "14", "premium_progress_bar_enabled": true,
               "verification_level": 2})
    );
}
