use super::*;
use crate::call::method;
use serde_json::json;

fn activity() -> ActivitySet {
    ActivitySet {
        name: "Pomodoro".into(),
        details: Some("Focus".into()),
        ..ActivitySet::default()
    }
}

#[test]
fn discords_sound_names_are_the_apps_own_sounds() {
    assert_eq!(builtin_sound("stream_started"), Some("stream_start"));
    assert_eq!(builtin_sound("stream_ended"), Some("stream_stop"));
    assert_eq!(builtin_sound("winter_user_join"), Some("join"));
    assert_eq!(builtin_sound("mention3"), Some("mention"));
    assert_eq!(builtin_sound("viewer_leave"), Some("viewer_leave"));
    assert_eq!(builtin_sound("vibing_wumpus"), None);
    for (_, event) in DISCORD_SOUNDS {
        assert!(SOUND_EVENTS.contains(&event), "{event}");
    }
}

#[test]
fn an_activity_is_checked_against_discords_limits() {
    assert_eq!(activity().problems(), Ok(()));
    assert_eq!(activity().activity_type(), Ok(0));
    let long = ActivitySet {
        name: "x".repeat(129),
        ..activity()
    };
    assert!(long.problems().unwrap_err().contains("1 to 128"));
    let streaming = ActivitySet {
        kind: Some("streaming".into()),
        ..activity()
    };
    assert!(streaming.problems().is_err(), "a stream needs its url");
    let live = ActivitySet {
        url: Some("https://www.twitch.tv/someone".into()),
        ..streaming.clone()
    };
    assert_eq!(live.problems(), Ok(()));
    assert_eq!(live.activity_type(), Ok(1));
    let elsewhere = ActivitySet {
        url: Some("https://example.com/live".into()),
        ..streaming
    };
    assert!(
        elsewhere.problems().is_err(),
        "Discord streams Twitch and YouTube"
    );
    let party = ActivitySet {
        party: Some(ActivityParty {
            id: Some("lobby".into()),
            size: Some((5, 4)),
        }),
        ..activity()
    };
    assert!(party.problems().is_err(), "five of four");
    let pictured = ActivitySet {
        large_image: Some("https://example.com/a.png".into()),
        ..activity()
    };
    assert!(pictured.problems().unwrap_err().contains("application_id"));
    let with_app = ActivitySet {
        application_id: Some("1234".into()),
        ..pictured
    };
    assert_eq!(with_app.problems(), Ok(()));
    let buttons = ActivitySet {
        buttons: vec![
            ActivityButton {
                label: "Site".into(),
                url: "http://example.com".into(),
            };
            1
        ],
        ..activity()
    };
    assert!(buttons.problems().unwrap_err().contains("https"));
    let three = ActivitySet {
        buttons: vec![
            ActivityButton {
                label: "Site".into(),
                url: "https://example.com".into(),
            };
            3
        ],
        ..activity()
    };
    assert!(three.problems().is_err());
}

#[test]
fn a_profile_write_keeps_to_discords_lengths() {
    assert!(ProfileSet::default().problems().is_err());
    let bio = ProfileSet {
        bio: Some("a".repeat(BIO_CHARS)),
        ..ProfileSet::default()
    };
    assert_eq!(bio.problems(), Ok(()));
    let long = ProfileSet {
        bio: Some("a".repeat(BIO_CHARS + 1)),
        ..ProfileSet::default()
    };
    assert!(long.problems().is_err());
    let pronouns = ProfileSet {
        pronouns: Some("they/them\u{202e}".into()),
        ..ProfileSet::default()
    };
    assert!(pronouns.problems().is_err());
}

#[test]
fn spotify_methods_read_their_payloads() {
    assert_eq!(
        SpotifyAction::of(method::SPOTIFY_NEXT, &json!(null)),
        Ok(SpotifyAction::Next)
    );
    assert_eq!(
        SpotifyAction::of(method::SPOTIFY_SEEK, &json!({ "position_ms": 5000 })),
        Ok(SpotifyAction::Seek { position_ms: 5000 })
    );
    assert!(SpotifyAction::of(method::SPOTIFY_VOLUME, &json!({ "percent": 101 })).is_err());
    assert!(SpotifyAction::of(method::SPOTIFY_REPEAT, &json!({ "mode": "all" })).is_err());
    assert_eq!(
        SpotifyAction::of(method::SPOTIFY_REPEAT, &json!({ "mode": "track" })),
        Ok(SpotifyAction::Repeat {
            mode: "track".into()
        })
    );
    for name in method::SPOTIFY {
        assert!(method::ALL.contains(&name), "{name}");
    }
}
