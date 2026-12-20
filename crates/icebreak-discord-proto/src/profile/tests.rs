use serde_json::json;

use super::*;

#[test]
fn a_frame_comes_from_its_collectible_with_the_back_layers_first() {
    let profile = json!({"user_profile": {"collectibles": [
        {"type": 1, "sku_id": "8"},
        {"type": 3, "sku_id": "9"},
    ]}, "guild_member_profile": {"collectibles": [
        {"type": "profile_frame", "sku_id": "10"},
    ]}});
    assert_eq!(frame_sku(&profile, false).as_deref(), Some("9"));
    assert_eq!(
        frame_sku(&profile, true).as_deref(),
        Some("10"),
        "the server's wins"
    );
    assert_eq!(frame_sku(&json!({"user_profile": {}}), false), None);
    let layers = frame(&json!({"sku_id": "9", "items": [{
        "sku_id": "9", "inner_width": 1200, "overflow_top": 304,
        "layers": [
            {"id": "a", "type": "staple", "order": "front", "anchor": "top"},
            {"id": "b", "type": "border", "order": "back"},
        ],
    }]}))
    .unwrap();
    assert_eq!(layers[0].kind, "border");
    assert_eq!(layers[0].anchor, "center");
    assert!(!layers[0].front && layers[1].front);
    assert!(
        layers[1]
            .src
            .ends_with("/media/v1/collectibles-shop/9/a/static")
    );
    assert_eq!(
        frame(&json!({"items": [{"sku_id": "8", "effects": []}]})),
        None
    );
}

#[test]
fn recent_activity_reads_songs_and_games_and_leaves_the_rest() {
    let entries = recent_entries(&json!({"entries": [
        {"content_type": 5, "ended_at": "2026-10-27T00:00:00+00:00", "extra": {"entries": [{"media": {
            "title": "A song", "artists": [{"name": "A band"}], "image_url": "https://art",
        }}]}},
        {"content_type": 1, "extra": {"game_name": "A game", "application_id": "42"},
         "traits": [{"type": 2, "duration_seconds": 600}, {"type": 8, "streak_count_days": 13}]},
        {"content_type": 7, "extra": {}},
    ]}));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].subtitle, "A band");
    assert!(entries[0].music && entries[0].at.is_some());
    assert_eq!(entries[0].streak, None);
    assert_eq!(entries[1].title, "A game");
    assert!(entries[1].game);
    assert_eq!(entries[1].streak, Some(13));
    assert_eq!(
        entries[1].picture.as_deref(),
        crate::activity::application_icon("42").as_deref()
    );
}

/// A streak shows from three days, on an entry from the last two days,
/// as Discord's client has it.
#[test]
fn a_streak_shows_from_three_days_on_a_new_entry() {
    let now = 1_800_000_000_000;
    let game = |days: u64, made_ms: u64| {
        json!({"id": crate::message::snowflake_at(made_ms).to_string(),
            "traits": [{"type": 8, "streak_count_days": days}]})
    };
    let hour = 60 * 60 * 1000;
    assert_eq!(streak(&game(3, now - hour), now), Some(3));
    assert_eq!(streak(&game(2, now - hour), now), None, "two days");
    assert_eq!(streak(&game(13, now - 47 * hour), now), Some(13));
    assert_eq!(streak(&game(13, now - 49 * hour), now), None, "too old");
    assert_eq!(streak(&json!({"traits": [{"type": 2}]}), now), None);
}

#[test]
fn a_listening_session_is_dated_by_its_id() {
    let outbox = json!({"entries": [{
        "id": "1522378878083924051", "content_type": 5,
        "expires_at": "2026-11-04T23:42:33+00:00",
        "extra": {"last_update": "2026-11-04T23:12:33+00:00", "entries": [
            {"media": {"title": "Song", "artists": [{"name": "Band"}]}},
        ]},
    }]});
    let entries = recent_entries(&outbox);
    assert_eq!(entries[0].at, Some(snowflake_ms("1522378878083924051")));
}

#[test]
fn the_servers_profile_wins_over_their_own() {
    let answer = json!({
        "user": {"id": "1400000000000000200", "username": "ann", "global_name": "Ann",
                 "avatar": "abc", "banner": null, "accent_color": 16711680},
        "user_profile": {"bio": "Hi, I'm **Ann**", "pronouns": "she/her", "banner": "def",
                         "accent_color": null},
        "guild_member_profile": {"guild_id": "10", "bio": "", "pronouns": "", "banner": "ghi",
                                 "accent_color": 255},
        "guild_member": {"nick": "Annie", "avatar": null, "roles": ["30", "31"],
                         "joined_at": "2026-09-01T09:00:00.000000+00:00"},
        "mutual_guilds": [{"id": "10", "nick": "Annie"}, {"id": "11", "nick": null}],
        "mutual_friends": [{"id": "3", "username": "bob", "global_name": "Bob"}],
    });
    let profile = parse(&answer, Some("10")).unwrap();
    assert_eq!(profile.name, "Annie");
    assert_eq!(profile.username, "ann");
    assert!(
        profile
            .avatar
            .ends_with("/avatars/1400000000000000200/abc.png?size=128")
    );
    assert!(
        profile
            .banner
            .as_deref()
            .unwrap()
            .ends_with("/guilds/10/users/1400000000000000200/banners/ghi.png?size=600")
    );
    assert_eq!(profile.accent, Some(255));
    assert_eq!(
        profile.pronouns.as_deref(),
        Some("she/her"),
        "an empty server one falls back"
    );
    assert_eq!(profile.bio.as_deref(), Some("Hi, I'm **Ann**"));
    assert_eq!(profile.roles, ["30", "31"]);
    assert_eq!(profile.joined, Some(1_788_253_200_000));
    assert_eq!(profile.created, 1_753_856_410_742);
    assert_eq!(
        profile.mutual_servers,
        [
            MutualServer {
                id: "10".into(),
                nick: Some("Annie".into())
            },
            MutualServer {
                id: "11".into(),
                nick: None
            }
        ]
    );
    assert_eq!(profile.mutual_friends[0].id, "3");
    assert_eq!(profile.mutual_friends[0].name, "Bob");
    assert!(profile.mutual_friends[0].avatar.contains("/embed/avatars/"));

    let own = parse_server(&answer, "10").unwrap();
    assert_eq!(own.name, "Annie");
    assert_eq!(own.pronouns, "", "the main profile's shows instead");
    assert_eq!(own.bio, "");
    assert_eq!(own.avatar, None);
    assert!(
        own.banner
            .as_deref()
            .unwrap()
            .ends_with("/guilds/10/users/1400000000000000200/banners/ghi.png?size=600")
    );
    assert_eq!(own.fallback.name, "Ann");
    assert_eq!(own.fallback.pronouns.as_deref(), Some("she/her"));

    // Her main profile: what she set, over her username and Discord's
    // default avatar.
    let main = parse_main(&answer).unwrap();
    assert_eq!(main.name, "Ann");
    assert_eq!(main.pronouns, "she/her");
    assert_eq!(main.bio, "Hi, I'm **Ann**");
    assert!(
        main.avatar
            .as_deref()
            .unwrap()
            .contains("/avatars/1400000000000000200/abc.png")
    );
    assert!(
        main.banner
            .as_deref()
            .unwrap()
            .ends_with("/banners/1400000000000000200/def.png?size=600")
    );
    assert_eq!(
        main.accent,
        Some(16_711_680),
        "the user's, as the profile's is null"
    );
    assert_eq!(main.fallback.name, "ann");
    assert!(main.fallback.avatar.contains("/embed/avatars/"));
    assert_eq!((main.fallback.bio, main.fallback.banner), (None, None));

    // Outside a server: their own banner and name.
    let profile = parse(&answer, None).unwrap();
    assert!(
        profile
            .banner
            .as_deref()
            .unwrap()
            .ends_with("/banners/1400000000000000200/def.png?size=600")
    );
    assert_eq!(profile.accent, Some(16_711_680));
}

#[test]
fn a_profile_lists_its_badges_in_discords_order() {
    let answer = json!({
        "user": {"id": "1400000000000000200", "username": "ann"},
        "badges": [
            {"id": "hypesquad_house_1", "description": "HypeSquad Bravery",
             "icon": "8a88d63823d8a71cd5e390baa45efa02",
             "link": "https://support.discord.com/hc/en-us/articles/360035962891"},
            {"id": "active_developer", "description": "Active Developer",
             "icon": "6bdc42827a38498929a4920da12695d9"},
            {"id": "broken", "description": "", "icon": "abc"},
            {"id": "no_icon", "description": "No icon"},
        ],
    });
    let profile = parse(&answer, None).unwrap();
    let ids: Vec<_> = profile
        .badges
        .iter()
        .map(|badge| badge.id.as_str())
        .collect();
    assert_eq!(
        ids,
        ["hypesquad_house_1", "active_developer"],
        "one without a description or a picture is left out"
    );
    assert_eq!(profile.badges[0].description, "HypeSquad Bravery");
    assert!(
        profile.badges[0]
            .icon
            .ends_with("/badge-icons/8a88d63823d8a71cd5e390baa45efa02.png")
    );
    assert!(profile.badges[0].link.is_some());
    assert_eq!(profile.badges[1].link, None);

    let none = json!({"user": {"id": "1", "username": "bob"}, "badges": null});
    assert!(parse(&none, None).unwrap().badges.is_empty());
}

#[test]
fn a_levelling_badge_takes_its_level_from_the_badges_answer() {
    let mut profile = parse(
        &json!({
            "user": {"id": "1", "username": "bob"},
            "badges": [
                {"id": "game_time", "description": "Spielzeit", "icon": "aaa",
                 "simple_icon_url": "https://cdn.example/ironclad.svg"},
                {"id": "quest_completed", "description": "Quest abgeschlossen", "icon": "7d9a"},
                {"id": "premium", "description": "Abonnent seit 06.05.26", "icon": "ccc"},
            ],
        }),
        None,
    )
    .unwrap();
    let quests_raster = ready::badge_icon("7d9a");
    with_levels(
        &mut profile.badges,
        &json!({"badges": [
            {"name": "Spielzeit", "info_label": "1.816 Stunden gespielt", "owned": true,
             "simple_icon_url": "https://cdn.example/ironclad.svg",
             "current_tier": "ironclad",
             "tiers": [
                 {"key": "casual", "name": "Locker", "complex_icon_static_url": "https://cdn.example/casual.svg"},
                 {"key": "ironclad", "name": "Eisern", "complex_icon_static_url": "https://cdn.example/big.svg"},
             ]},
            {"name": "Quests", "info_label": "7 Quests Abgeschlossen", "owned": true,
             "simple_icon_url": "https://cdn.example/quest.svg", "simple_icon_raster_url": quests_raster},
            {"name": "Streaming", "info_label": "1 Stunde", "owned": false,
             "simple_icon_url": "https://cdn.example/none.svg"},
        ]}),
    );
    let time = profile.badges[0].level.as_ref().unwrap();
    assert_eq!(time.kind.as_deref(), Some("Spielzeit"));
    assert_eq!(time.title, "Eisern");
    assert_eq!(time.progress, "1.816 Stunden gespielt");
    assert_eq!(time.picture, "https://cdn.example/big.svg");
    // One without levels is named for itself, with its small picture.
    let quests = profile.badges[1].level.as_ref().unwrap();
    assert_eq!(
        (quests.kind.as_deref(), quests.title.as_str()),
        (None, "Quests")
    );
    assert_eq!(quests.picture, "https://cdn.example/quest.svg");
    // Nitro isn't in the answer, so it keeps its description alone.
    assert_eq!(profile.badges[2].level, None);
}

#[test]
fn reads_the_theme_the_server_or_the_person_set() {
    let answer = json!({
        "user": {"id": "1400000000000000200", "username": "ann"},
        "user_profile": {"theme_colors": [1052945, 6631526]},
        "guild_member_profile": {"guild_id": "10", "theme_colors": null},
    });
    assert_eq!(
        parse(&answer, Some("10")).unwrap().theme,
        Some([1052945, 6631526])
    );
    let own = json!({"user": {"id": "1"}, "user_profile": {"theme_colors": [1]}});
    assert_eq!(parse(&own, None).unwrap().theme, None, "needs both");
    assert_eq!(
        parse(&json!({"user": {"id": "1"}}), None).unwrap().theme,
        None
    );
}
