use super::*;

#[test]
fn a_free_accounts_command_is_told_it_needs_premium() {
    let premium = json!({"error": {"status": 403,
        "message": "Player command failed: Premium required", "reason": "PREMIUM_REQUIRED"}});
    assert_eq!(
        refusal(StatusCode::FORBIDDEN, &premium, None),
        Refusal::Premium
    );
    let worded = json!({"error": {"status": 403, "message": "Premium required"}});
    assert_eq!(
        refusal(StatusCode::FORBIDDEN, &worded, None),
        Refusal::Premium
    );
    let device = json!({"error": {"status": 404, "reason": "NO_ACTIVE_DEVICE"}});
    assert_eq!(
        refusal(StatusCode::NOT_FOUND, &device, None),
        Refusal::NoDevice
    );
    assert_eq!(
        refusal(StatusCode::TOO_MANY_REQUESTS, &Value::Null, Some(3)),
        Refusal::RateLimited(Some(3))
    );
    assert!(Refusal::Premium.to_string().contains("Premium"));
}

#[test]
fn what_plays_is_read_from_the_player_and_from_the_activity() {
    let state = json!({"is_playing": true, "progress_ms": 1000, "shuffle_state": false,
        "repeat_state": "off", "device": {"name": "Phone", "volume_percent": 40},
        "item": {"name": "Song", "uri": "spotify:track:1", "duration_ms": 3000,
                 "artists": [{"name": "A"}, {"name": "B"}], "album": {"name": "Album",
                 "images": [{"url": "https://i.scdn.co/image/big"}, {"url": "https://i.scdn.co/image/small"}]}}});
    let now = now_of(&state, 0);
    assert_eq!(now["track"], "Song");
    assert_eq!(now["artists"], json!(["A", "B"]));
    assert_eq!(now["album"], "Album");
    assert_eq!(now["album_art"], "https://i.scdn.co/image/big");
    assert_eq!(now["volume"], 40);
    assert_eq!(now_of(&Value::Null, 0), Value::Null);
    let activity = json!({"details": "Song", "state": "A; B", "sync_id": "1",
        "timestamps": {"start": 1000, "end": 4000},
        "assets": {"large_text": "Album", "large_image": "spotify:ab67"},
        "metadata": {"type": "track"}});
    let shared = now_of_activity(Some(&activity), 2000);
    assert_eq!(shared["uri"], "spotify:track:1");
    assert_eq!(shared["position_ms"], 1000);
    assert_eq!(shared["duration_ms"], 3000);
    assert_eq!(shared["album_art"], "https://i.scdn.co/image/ab67");
    assert_eq!(now_of_activity(None, 0), json!({"playing": false}));
}

/// Spotify names a cover on `i.scdn.co` or on one of its `spotifycdn.com`
/// hosts; a plugin's player asks for the picture of `i.scdn.co` only, so
/// every song shows its cover whichever host the answer named.
#[test]
fn a_cover_is_one_picture_whichever_spotify_host_names_it() {
    for url in [
        "https://i.scdn.co/image/ab67616d0000b273abc",
        "https://image-cdn-ak.spotifycdn.com/image/ab67616d0000b273abc",
        "https://image-cdn-fa.spotifycdn.com/image/ab67616d0000b273abc?size=big",
    ] {
        let state = json!({"is_playing": true, "progress_ms": 1000,
            "item": {"name": "Song", "uri": "spotify:track:1", "duration_ms": 3000,
                "album": {"name": "Album", "images": [{"url": url}]}}});
        assert_eq!(
            now_of(&state, 0)["album_art"],
            "https://i.scdn.co/image/ab67616d0000b273abc",
            "{url}"
        );
    }
    // Not Spotify's: left as it was, for the plugin's own host check.
    let elsewhere =
        json!({"item": {"album": {"images": [{"url": "https://evil.example/image/x"}]}}});
    assert_eq!(
        now_of(&elsewhere, 0)["album_art"],
        "https://evil.example/image/x"
    );
    assert_eq!(cover_id("https://i.scdn.co/image/"), None);
    assert_eq!(cover_id("https://i.scdn.co.evil.example/image/x"), None);
    assert_eq!(cover_id("http://i.scdn.co/image/x"), None);
    assert_eq!(cover_id("https://i.scdn.co/other/x"), None);
}
