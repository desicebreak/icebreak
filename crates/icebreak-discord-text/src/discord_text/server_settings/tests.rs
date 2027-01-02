use super::{bodies::guild_body, *};
use icebreak_protocol::chat::ServerTrait;
use serde_json::json;

#[test]
fn a_profile_change_sends_only_what_changed() {
    let change = ServerSettingsChange::Profile {
        name: Some("Crew".into()),
        description: None,
        icon: Some(None),
        banner: Some(0x00_1c90),
        traits: Some(vec![ServerTrait {
            emoji: Some("🐛".into()),
            label: "Bugs".into(),
        }]),
        games: Some(vec!["7".into()]),
        visibility: Some(2),
    };
    assert_eq!(
        profile_body(&change),
        json!({"name": "Crew", "icon": null, "brand_color_primary": "#001c90",
               "traits": [{"emoji_id": null, "emoji_name": "🐛", "emoji_animated": false,
                           "label": "Bugs", "position": 0}],
               "game_application_ids": ["7"], "visibility": 2})
    );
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
        features: Some(vec!["COMMUNITY".into()]),
        widget: Some(ServerWidget::default()),
    };
    assert_eq!(
        guild_body(&change),
        json!({"system_channel_id": null, "system_channel_flags": 5,
               "afk_channel_id": "14", "premium_progress_bar_enabled": true,
               "verification_level": 2, "features": ["COMMUNITY"]}),
        "the widget goes on its own"
    );
}

#[test]
fn a_safety_change_sends_its_features_or_the_alerts_channel() {
    let features = ServerSettingsChange::Safety {
        features: Some(vec!["BANNER".into(), "PRUNE_REQUIRES_ADMIN".into()]),
        alerts_channel: None,
    };
    assert_eq!(
        guild_body(&features),
        json!({"features": ["BANNER", "PRUNE_REQUIRES_ADMIN"]})
    );
    let channel = ServerSettingsChange::Safety {
        features: None,
        alerts_channel: Some("11".into()),
    };
    assert_eq!(
        guild_body(&channel),
        json!({"safety_alerts_channel_id": "11"})
    );
}
