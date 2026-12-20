use super::*;
use serde_json::json;

#[test]
fn roles_read_highest_first_with_what_manages_them() {
    let roles = parse_roles(&json!([
        {"id": "1", "name": "@everyone", "permissions": "1024", "position": 0, "color": 0},
        {"id": "3", "name": "Bot", "position": 2, "managed": true, "tags": {"bot_id": "9"},
         "colors": {"primary_color": 255, "secondary_color": 65280, "tertiary_color": null}},
        {"id": "2", "name": "Mods", "permissions": "8192", "position": 1, "color": 3447003,
         "hoist": true, "icon": "abc", "unicode_emoji": ""},
    ]));
    let ids: Vec<&str> = roles.iter().map(|role| role.id.as_str()).collect();
    assert_eq!(ids, ["3", "2", "1"]);
    assert_eq!(roles[0].managed, Some(Managed::Bot));
    assert_eq!(
        (
            roles[0].color,
            roles[0].secondary_color,
            roles[0].tertiary_color
        ),
        (255, Some(65280), None)
    );
    assert_eq!((roles[1].permissions, roles[1].color), (8192, 3447003));
    assert!(roles[1].hoist && roles[1].unicode_emoji.is_none());
    assert!(
        roles[1]
            .icon
            .as_deref()
            .unwrap()
            .contains("/role-icons/2/abc.png")
    );
}

#[test]
fn a_profile_reads_as_server_profile_shows_it() {
    let profile = parse_profile(
        "1",
        &json!({"id": "1", "name": "Crew", "icon_hash": "abc", "description": null}),
    );
    assert_eq!(profile.name, "Crew");
    assert_eq!(profile.description, "");
    assert!(profile.icon.unwrap().ends_with("/icons/1/abc.png?size=128"));
}

#[test]
fn a_guild_reads_from_its_top_or_its_properties() {
    let settings = parse_guild(&json!({"id": "1", "properties": {
        "system_channel_id": "11", "system_channel_flags": 5,
        "default_message_notifications": 1, "afk_channel_id": null,
        "afk_timeout": 900, "banner": "b", "splash": null,
        "premium_progress_bar_enabled": true, "premium_tier": 2,
        "features": ["BANNER", "INVITE_SPLASH"],
    }}));
    assert_eq!(settings.system_channel.as_deref(), Some("11"));
    assert_eq!(
        (settings.system_flags, settings.default_notifications),
        (5, 1)
    );
    assert_eq!(
        (settings.afk_channel.as_deref(), settings.afk_timeout),
        (None, 900)
    );
    assert!(
        settings
            .banner
            .as_deref()
            .unwrap()
            .ends_with("/banners/1/b.png?size=600")
    );
    assert!(settings.progress_bar && settings.has("BANNER"));
    let update = parse_guild(&json!({"id": "1", "premium_tier": 1, "afk_timeout": 60}));
    assert_eq!((update.premium_tier, update.afk_timeout), (1, 60));
}

#[test]
fn a_soundboard_sound_reads_with_uploader_and_volume() {
    let sound = parse_soundboard_sound(&json!({
        "sound_id": "42",
        "name": "Airhorn",
        "volume": 0.75,
        "emoji_id": null,
        "emoji_name": "📯",
        "available": true,
        "user": {"id": "7", "username": "alice", "global_name": "Alice", "avatar": null}
    }))
    .expect("soundboard sound");
    assert_eq!(sound.id, "42");
    assert_eq!(sound.name, "Airhorn");
    assert!((sound.volume - 0.75).abs() < 1e-6);
    assert_eq!(sound.emoji_name.as_deref(), Some("📯"));
    assert_eq!(sound.user_id.as_deref(), Some("7"));
    assert_eq!(
        sound.user.as_ref().map(|u| u.username.as_str()),
        Some("alice")
    );
}
