use serde_json::json;

use super::*;

/// Each of `values` read on its own: a presence keeps five.
fn one_each(values: &Value) -> Vec<Activity> {
    values
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|value| activities(&json!([value])).to_vec())
        .collect()
}

#[test]
fn subline_names_the_activity_without_a_status_and_bullets_a_status() {
    let parsed = activities(&json!([
        {"type": 0, "name": "Factorio"},
    ]));
    let without = subline(&parsed, Some("Playing Factorio"));
    assert_eq!(
        without,
        Subline {
            icon: 1,
            bullet: false,
            name: Some("Factorio".into()),
            more: 0,
        }
    );
    let with = subline(&parsed, Some("IT, AI and Games"));
    assert_eq!(
        with,
        Subline {
            icon: 1,
            bullet: true,
            name: None,
            more: 0,
        }
    );
    assert_eq!(
        subline(&parsed, None).name.as_deref(),
        Some("Factorio"),
        "no custom status: the activity's words"
    );
    assert_eq!(subline(&[], Some("brb")), Subline::default());
    let hang = activities(&json!([{"type": 6, "state": "custom", "details": "Chilling"}]));
    assert_eq!(subline(&hang, Some("Chilling")), Subline::default());
}

/// Each kind's icon and words under a name, as Discord's
/// ActivityStatus (web module 566903 and 835072) picks them.
#[test]
fn subline_words_and_icons_follow_discords_activity_status() {
    let parsed = one_each(&json!([
        {"type": 0, "name": "Factorio", "details": "Building"},
        {"type": 1, "name": "Twitch", "details": "Speedrun", "url": "https://twitch.tv/ann"},
        {"type": 2, "name": "Spotify", "details": "Song", "state": "Ann; Bo"},
        {"type": 2, "name": "Good Looking", "details": "Baby, I'm high octane"},
        {"type": 3, "name": "YouTube", "details": "A video"},
        {"type": 5, "name": "Arena", "details": "Finals"},
    ]));
    let words: Vec<_> = parsed
        .iter()
        .map(|activity| {
            (
                subline(std::slice::from_ref(activity), None).icon,
                activity.short(),
            )
        })
        .collect();
    assert_eq!(
        words,
        [
            (1, Some("Factorio".into())),
            (3, Some("Speedrun".into())),
            (2, Some("Ann, Bo".into())),
            (2, Some("Good Looking".into())),
            (3, Some("YouTube".into())),
            (1, Some("Arena".into())),
        ]
    );
    assert_eq!(parsed[2].line().as_deref(), Some("Listening to Ann, Bo"));
    assert_eq!(subline(&parsed, None).more, 5, "+5 past the first");
    let named = one_each(&json!([
        {"type": 1, "name": "Twitch", "details": "Speedrun", "status_display_type": 0},
    ]));
    assert_eq!(
        named[0].short().as_deref(),
        Some("Twitch"),
        "0 asks for the name"
    );
    let shown = activities(&json!([
        {"type": 2, "name": "Music", "details": "Song", "state": "Artist", "status_display_type": 1},
        {"type": 2, "name": "Music", "details": "Song", "state": "Artist", "status_display_type": 2},
        {"type": 2, "name": "Music", "details": "Song", "status_display_type": 1},
    ]));
    assert_eq!(shown[0].short().as_deref(), Some("Artist"));
    assert_eq!(shown[1].short().as_deref(), Some("Song"));
    assert_eq!(
        shown[2].short().as_deref(),
        Some("Music"),
        "no state: the name"
    );
    assert_eq!(subline(&shown, None).more, 0, "one card per name");
}

/// The card headings of Discord's web module 770689.
#[test]
fn headings_name_the_app_only_once_there_are_details() {
    let parsed = one_each(&json!([
        {"type": 0, "name": "Halo"},
        {"type": 0, "name": "Halo", "platform": "xbox"},
        {"type": 0, "name": "Astro", "platform": "ps5"},
        {"type": 1, "name": "Twitch", "url": "https://twitch.tv/ann"},
        {"type": 1, "name": "Mine", "url": "https://twitch.tv/ann"},
        {"type": 2, "name": "Good Looking", "details": "Baby"},
        {"type": 2, "name": "Radio"},
        {"type": 3, "name": "YouTube", "details": "A video"},
        {"type": 3, "name": "Films"},
        {"type": 5, "name": "Arena", "details": "Finals"},
        {"type": 5, "name": "Cup"},
        {"type": 6, "name": "Hang Status", "state": "chilling"},
    ]));
    let headings: Vec<_> = parsed.iter().map(Activity::heading).collect();
    let want = [
        Some("Playing"),
        Some("Playing on Xbox"),
        Some("Playing on PlayStation"),
        Some("Streaming Twitch"),
        Some("Streaming"),
        Some("Listening to Good Looking"),
        Some("Listening to"),
        Some("Watching YouTube"),
        Some("Watching"),
        Some("Competing in Arena"),
        Some("Competing in"),
        None,
    ];
    assert_eq!(
        headings,
        want.map(|heading| heading.map(str::to_owned)).to_vec()
    );
}

#[test]
fn shown_leaves_out_hang_and_repeats() {
    let parsed = activities(&json!([
        {"type": 6, "name": "Hang Status", "state": "chilling"},
        {"type": 0, "name": "Halo", "application_id": "1"},
        {"type": 0, "name": "Halo 2", "application_id": "1"},
        {"type": 2, "name": "Spotify"},
        {"type": 2, "name": "Spotify", "details": "Again"},
    ]));
    let names: Vec<_> = shown(&parsed)
        .iter()
        .map(|activity| &*activity.name)
        .collect();
    assert_eq!(names, ["Halo", "Spotify"]);
}

#[test]
fn reads_a_game_with_its_pictures_and_times() {
    let parsed = activities(&json!([
        {"type": 4, "name": "Custom Status", "state": "brb"},
        {"type": 0, "name": "Factorio", "application_id": "42",
         "details": " Building a base ", "state": "In a party", "party": {"size": [2, 4]},
         "timestamps": {"start": 1_700_000_000_000_u64},
         "assets": {"large_image": "777", "large_text": "Nauvis", "small_image": "mp:external/a/b.png"}},
    ]));
    assert_eq!(parsed.len(), 1, "the custom status isn't one");
    let game = &parsed[0];
    assert_eq!((game.kind, &*game.name), (Kind::Playing, "Factorio"));
    assert_eq!(game.details.as_deref(), Some("Building a base"));
    assert_eq!(game.party, Some((2, 4)));
    assert_eq!(game.start, Some(1_700_000_000_000));
    assert_eq!(
        game.large_image.as_deref(),
        Some("https://cdn.discordapp.com/app-assets/42/777.png?size=160")
    );
    assert_eq!(game.large_text.as_deref(), Some("Nauvis"));
    assert_eq!(
        game.small_image.as_deref(),
        Some("https://media.discordapp.net/external/a/b.png")
    );
    assert_eq!(game.heading().as_deref(), Some("Playing"));
    assert_eq!(game.created, None);
}

#[test]
fn small_pictures_ask_for_the_smaller_copy() {
    assert_eq!(
        small_picture("https://i.scdn.co/image/ab67616d0000b273abc"),
        "https://i.scdn.co/image/ab67616d00004851abc"
    );
    assert_eq!(
        small_picture("https://i.ytimg.com/vi/abc/hqdefault.jpg"),
        "https://i.ytimg.com/vi/abc/default.jpg"
    );
    let proxied = format!("{}/external/a/b.png", ready::media());
    assert_eq!(
        small_picture(&proxied),
        format!("{proxied}?width=96&height=96")
    );
    let icon = "https://cdn.discordapp.com/app-icons/42/abc.png?size=160";
    assert_eq!(small_picture(icon), icon);
}

#[test]
fn reads_spotify_and_hang_statuses() {
    let parsed = activities(&json!([
        {"type": 2, "name": "Spotify", "details": "Song", "state": "Artist",
         "timestamps": {"start": "1000", "end": "181000"},
         "assets": {"large_image": "spotify:ab67616d0000b273"}},
        {"type": 6, "name": "Hang Status", "state": "brb:illocons"},
        {"type": 6, "name": "Hang Status", "state": "custom", "details": "Cooking",
         "emoji": {"name": "🍳"}},
    ]));
    assert_eq!(parsed[0].heading().as_deref(), Some("Listening to Spotify"));
    assert!(parsed[0].spotify());
    assert_eq!(parsed[0].link, None, "a song without its id links nowhere");
    assert_eq!(
        (parsed[0].start, parsed[0].end),
        (Some(1000), Some(181_000))
    );
    assert_eq!(
        parsed[0].large_image.as_deref(),
        Some("https://i.scdn.co/image/ab67616d0000b273")
    );
    assert_eq!(&*parsed[1].name, "Be right back");
    assert_eq!(
        (&*parsed[2].name, parsed[2].emoji.as_deref()),
        ("Cooking", Some("🍳"))
    );
}

#[test]
fn a_spotify_song_links_to_its_page() {
    let parsed = activities(&json!([
        {"type": 2, "name": "Spotify", "sync_id": "6kkwzB6hXLIONkEk9JciA6"},
        {"type": 2, "name": "Spotify", "sync_id": "4rOoJ6Egrf8K2IrywzwOMk", "metadata": {"type": "episode"}},
        {"type": 2, "name": "Spotify", "sync_id": "../x"},
        {"type": 0, "name": "Spotify", "sync_id": "6kkwzB6hXLIONkEk9JciA6"},
    ]));
    let links: Vec<_> = parsed
        .iter()
        .map(|activity| activity.link.as_deref())
        .collect();
    assert_eq!(
        links,
        [
            Some("https://open.spotify.com/track/6kkwzB6hXLIONkEk9JciA6"),
            Some("https://open.spotify.com/episode/4rOoJ6Egrf8K2IrywzwOMk"),
            None,
            None,
        ]
    );
}

#[test]
fn a_detected_game_shows_its_icon_and_its_line() {
    let parsed = activities(&json!([
        {"type": 0, "name": "Factorio", "application_id": "42"},
        {"type": 1, "name": "Twitch", "details": "Speedrun", "url": "https://twitch.tv/ann"},
        {"type": 1, "name": "Twitch", "url": "javascript:alert(1)"},
    ]));
    let icon = parsed[0].large_image.as_deref().unwrap();
    assert_eq!(icon_application(icon), Some("42"));
    assert_eq!(parsed[0].line().as_deref(), Some("Playing Factorio"));
    assert_eq!(parsed[1].line().as_deref(), Some("Streaming Speedrun"));
    assert_eq!(parsed[1].heading().as_deref(), Some("Streaming Twitch"));
    assert_eq!(parsed[1].url.as_deref(), Some("https://twitch.tv/ann"));
    assert_eq!(parsed[2].url, None, "only web addresses open");
    let found = json!({"id": "42", "icon": "abc"});
    assert_eq!(
        icon_url(&found).as_deref(),
        Some("https://cdn.discordapp.com/app-icons/42/abc.png?size=160")
    );
}

#[test]
fn leaves_out_pictures_with_odd_keys() {
    for key in [
        "mp:../x",
        "spotify:a/b",
        "nothing:1",
        "../1",
        "mp:a b",
        "1?x",
    ] {
        assert_eq!(image(Some("42"), key), None, "{key}");
    }
    assert_eq!(image(None, "777"), None, "an asset needs its application");
    assert!(outside_picture("https://i.ytimg.com/vi/abc/hqdefault.jpg"));
    assert!(!outside_picture("https://i.ytimg.com.example.com/vi/abc"));
}

#[test]
fn own_activities_gather_this_session_and_another_as_discords_client_does() {
    let status = json!({"type": 4, "name": "Custom Status", "state": "tea"});
    let song = json!({"type": 2, "name": "Spotify", "details": "Here"});
    let sessions = json!([
        {"session_id": "mine", "active": true, "activities": [{"type": 0, "name": "Mine"}]},
        {"session_id": "idle", "active": false, "activities": [{"type": 0, "name": "Idle"}]},
        {"session_id": "all", "active": true, "activities": [
            status,
            {"type": 2, "name": "Spotify", "details": "Elsewhere"},
            {"type": 0, "name": "Plain"},
            {"type": 0, "name": "Rich", "details": "In a match"},
        ]},
        {"session_id": "phone", "active": true, "activities": [{"type": 3, "name": "Later"}]},
    ]);
    let other = elsewhere(&sessions, Some("mine"));
    assert_eq!(other.len(), 4, "the first other active session");
    let shown = own(&[status.clone(), song], &other);
    let names: Vec<_> = shown
        .iter()
        .map(|activity| (activity.kind, activity.details.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            (Kind::Playing, Some("In a match")),
            (Kind::Listening, Some("Here")),
        ],
        "games first, the richest game alone, and this session's song over another's"
    );
    assert_eq!(elsewhere(&json!(null), None), Vec::<Value>::new());
    assert!(
        own(&[status], &[]).is_empty(),
        "a custom status has its own line"
    );
}

#[test]
fn reads_rich_presence_buttons_with_the_addresses_sent() {
    let sent = activities(&json!([{
        "type": 0,
        "name": "Factorio",
        "session_id": "b0b5e551000000000000000000fac70f",
        "buttons": ["Join the factory", "Mod list", "A third"],
        "metadata": {"button_urls": ["https://factorio.com/", "javascript:alert(1)"]},
    }]));
    let rich = sent[0].buttons.as_deref().expect("its buttons");
    let buttons: Vec<_> = rich
        .list
        .iter()
        .map(|button| (&*button.label, button.url.as_deref()))
        .collect();
    assert_eq!(
        buttons,
        [
            ("Join the factory", Some("https://factorio.com/")),
            ("Mod list", None),
        ],
        "two at most, as Discord shows, and only web addresses"
    );
    assert!(rich.metadata);
    assert_eq!(
        rich.session_id.as_deref(),
        Some("b0b5e551000000000000000000fac70f")
    );
    // As others' presences mostly come: the labels alone.
    let labels = activities(&json!([{
        "type": 0,
        "name": "Factorio",
        "session_id": "b0b5e551000000000000000000fac70f",
        "buttons": ["Join the factory", "Mod list"],
    }]));
    let rich = labels[0].buttons.as_deref().expect("its buttons");
    assert_eq!(rich.list.len(), 2);
    assert!(rich.list.iter().all(|button| button.url.is_none()));
    assert!(!rich.metadata, "nothing to read them from");
    // An activity without buttons keeps nothing of them, its session
    // included.
    let none = activities(&json!([
        {"type": 0, "name": "Zed", "session_id": "abc"},
        {"type": 0, "name": "Halo", "session_id": "abc", "buttons": []},
    ]));
    assert!(none.iter().all(|activity| activity.buttons.is_none()));
    // What Discord gives on a click, in the buttons' order.
    let urls = button_urls(&json!({
        "button_urls": ["https://factorio.com/", "javascript:alert(1)", "https://example.com/"],
    }));
    assert_eq!(&*urls, [Some("https://factorio.com/".into()), None]);
    assert!(button_urls(&json!({})).is_empty());
}
