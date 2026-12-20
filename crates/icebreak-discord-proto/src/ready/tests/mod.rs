use serde_json::json;

use super::*;

mod channel_permissions;
mod falls_back_to_default;

#[test]
fn channel_changes_share_threads_until_a_thread_changes() {
    let mut server = Server::default();
    server.put_thread(&serde_json::json!({"id":"123","type":11,"parent_id":"1","name":"thread","thread_metadata":{}}));
    let old = server.clone();
    server.put_channel(&serde_json::json!({"id":"1","type":0,"name":"renamed"}));
    assert!(Arc::ptr_eq(&old.threads, &server.threads));
    server.remove_channel("123");
    assert_eq!(old.threads.len(), 1);
    assert!(server.threads.is_empty());
}

#[test]
fn emoji_names_keep_their_order_on_case_insensitive_ties() {
    let list = emojis(
        &serde_json::json!([{"name":"Z","id":"1"},{"name":"a","id":"2"},{"name":"A","id":"3"}]),
    );
    assert_eq!(
        list.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
        ["2", "3", "1"]
    );
}

#[test]
fn preserves_exact_channel_types_for_component_filters() {
    for kind in [0, 2, 5, 10, 11, 12, 13, 15, 16] {
        let channel = parse_channel(&serde_json::json!({"id": "1", "type": kind})).unwrap();
        assert_eq!(channel.channel_type, Some(kind as u8));
    }
}

#[test]
fn roles_at_one_position_rank_by_id_the_older_higher() {
    let names = [
        ("900", "Server Booster"),
        ("12", "contributor"),
        ("5", "Mods"),
    ];
    let server = Server {
        id: "1".into(),
        role_names: Arc::new(
            names
                .iter()
                .map(|(id, name)| (id.to_string(), name.to_string()))
                .collect(),
        ),
        role_positions: Arc::new(
            [("900", 2), ("12", 2), ("5", 3)]
                .iter()
                .map(|(id, position)| (id.to_string(), *position))
                .collect(),
        ),
        ..Server::default()
    };
    let roles: Vec<String> = ["900", "12", "5"].iter().map(|id| id.to_string()).collect();
    let named: Vec<String> = server
        .named_roles(&roles)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(named, ["Mods", "contributor", "Server Booster"]);
}

#[test]
fn servers_offer_their_tag_from_their_profile() {
    let guild = json!({"id": "9", "properties": {"profile": {"tag": "GUYS", "badge": "abc"}}});
    let tag = offered_tag(&guild).unwrap();
    assert_eq!(&*tag.text, "GUYS");
    assert!(
        tag.badge
            .unwrap()
            .ends_with("/clan-badges/9/abc.png?size=32")
    );
    assert_eq!(offered_tag(&json!({"id": "9", "profile": null})), None);
}

#[test]
fn only_lottie_sticker_addresses_are_lottie() {
    assert!(lottie_sticker(&sticker("9", STICKER_LOTTIE)));
    for url in [
        sticker("9", 1),
        sticker("9", STICKER_GIF),
        format!("{}/stickers/.json", cdn()),
        format!("{}/stickers/9.json?x=1", cdn()),
        format!("{}/attachments/1/2/9.json", cdn()),
        "https://example.com/stickers/9.json".into(),
    ] {
        assert!(!lottie_sticker(&url), "{url}");
    }
}

#[test]
fn reads_user_ready_guilds() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{
            "id": "10",
            "properties": {"name": "Test", "icon": "abc"},
            "channels": [
                {"id": "12", "name": "Second", "type": 2, "position": 2, "user_limit": 0},
                {"id": "11", "name": "general", "type": 0, "position": 0},
                {"id": "13", "name": "Lounge", "type": 2, "position": 1, "user_limit": 4},
            ],
        }],
    });
    assert_eq!(user_id(&ready), Some("1"));
    let mut servers = servers(&ready);
    assert_eq!(servers[0].name, "Test");
    assert_eq!(
        servers[0].icon.as_deref(),
        Some("https://cdn.discordapp.com/icons/10/abc.png?size=128")
    );
    let names: Vec<_> = servers[0]
        .voice_channels
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Lounge", "Second"]);
    assert_eq!(servers[0].voice_channels[0].voice_limit.unwrap().get(), 4);
    assert_eq!(servers[0].voice_channels[1].voice_limit, None);
    servers[0].put_channel(
        &json!({"id": "13", "name": "Lounge", "type": 2, "position": 1, "user_limit": 0}),
    );
    assert_eq!(servers[0].voice_channels[0].voice_limit, None);
}

/// A role whose name is a gradient gives its members' names the
/// second colour too, from the highest coloured role only.
#[test]
fn a_gradient_roles_second_colour_ends_its_members_names() {
    let mut server = Server {
        role_gradients_allowed: true,
        ..Server::default()
    };
    server.put_role(&json!({"id": "1", "name": "Fade", "position": 5, "color": 0xff0000,
        "colors": {"primary_color": 0xff0000, "secondary_color": 0x0000ff, "tertiary_color": null}}));
    server.put_role(
        &json!({"id": "2", "name": "Plain", "position": 9, "color": 0x00ff00,
        "colors": {"primary_color": 0x00ff00, "secondary_color": null}}),
    );
    server.put_role(
        &json!({"id": "3", "name": "Low", "position": 1, "color": 0x111111,
        "colors": {"primary_color": 0x111111, "secondary_color": 0x222222}}),
    );
    let has = |roles: &[&str]| {
        roles
            .iter()
            .map(|role| (*role).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(server.gradient(&has(&["1"])), Some((0x0000ff, None)));
    assert_eq!(server.color(&has(&["1"])), Some(0xff0000));
    assert_eq!(
        server.gradient(&has(&["1", "2"])),
        None,
        "the plain role is higher"
    );
    assert_eq!(server.gradient(&has(&["1", "3"])), Some((0x0000ff, None)));
    server.put_role(&json!({"id": "4", "name": "Holo", "position": 20, "color": 0xa9c9ff,
        "colors": {"primary_color": 0xa9c9ff, "secondary_color": 0xffbbec, "tertiary_color": 0xffc3a0}}));
    assert_eq!(
        server.gradient(&has(&["4"])),
        Some((0xffbbec, Some(0xffc3a0))),
        "holographic: a third colour"
    );
    // Without the server's ENHANCED_ROLE_COLORS the role's colours
    // stay on it, but its name is the one colour, as in Discord's client.
    server.role_gradients_allowed = false;
    assert_eq!(server.gradient(&has(&["4"])), None, "the perk is gone");
    server.role_gradients_allowed = true;
    server.put_role(&json!({"id": "1", "name": "Fade", "position": 5, "color": 0xff0000}));
    assert_eq!(server.gradient(&has(&["1"])), None, "made plain again");
}

/// A server's roles may be gradients only with ENHANCED_ROLE_COLORS.
#[test]
fn role_gradients_follow_the_servers_feature() {
    let guild = |features: &[&str]| {
        json!({
            "id": "10",
            "properties": {"name": "Test", "features": features},
            "roles": [{"id": "20", "name": "Fade", "permissions": "0", "position": 2,
                "color": 0xff0000, "colors": {"primary_color": 0xff0000, "secondary_color": 0x0000ff}}],
        })
    };
    let mine = ["20".to_owned()];
    let plain = server(&guild(&[])).unwrap();
    assert_eq!(plain.gradient(&mine), None);
    assert_eq!(plain.color(&mine), Some(0xff0000));
    let enhanced = server(&guild(&["ENHANCED_ROLE_COLORS"])).unwrap();
    assert_eq!(enhanced.gradient(&mine), Some((0x0000ff, None)));
}

#[test]
fn role_icons_show_only_where_the_server_may_have_them() {
    let guild = |tier: u64, features: &[&str]| {
        json!({
            "id": "10",
            "properties": {"name": "Test", "premium_tier": tier, "features": features},
            "roles": [
                {"id": "10", "name": "@everyone", "permissions": "0", "position": 0},
                {"id": "20", "name": "Mods", "permissions": "0", "position": 2, "icon": "abc"},
            ],
        })
    };
    let mine = ["20".to_owned()];
    for (tier, features, shown) in [
        (0, &[][..], false),
        (1, &["BANNER"][..], false),
        (2, &[][..], true),
        (3, &[][..], true),
        (0, &["ROLE_ICONS"][..], true),
    ] {
        let server = server(&guild(tier, features)).unwrap();
        assert_eq!(server.role_icon(&mine).is_some(), shown, "tier {tier}");
        assert_eq!(server.group_role_icon("20").is_some(), shown, "tier {tier}");
    }
    let server = server(&guild(2, &[])).unwrap();
    assert!(
        server
            .role_icon(&mine)
            .unwrap()
            .contains("/role-icons/20/abc.png")
    );
}

#[test]
fn channels_say_what_their_icons_mark() {
    let guild = json!({
        "id": "10",
        "properties": {"name": "Test", "rules_channel_id": "11", "afk_channel_id": "15"},
        "roles": [{"id": "10", "name": "@everyone", "permissions": (VIEW_CHANNEL | CONNECT).to_string(), "position": 0}],
        "channels": [
            {"id": "11", "name": "rules", "type": 0, "position": 0},
            {"id": "12", "name": "news", "type": 5, "position": 1, "nsfw": true},
            {"id": "13", "name": "art", "type": 16, "position": 2},
            {"id": "14", "name": "staff", "type": 0, "position": 3,
             "permission_overwrites": [{"id": "10", "type": 0, "allow": "0", "deny": VIEW_CHANNEL.to_string()}]},
            {"id": "15", "name": "Lounge", "type": 2, "position": 0,
             "permission_overwrites": [{"id": "10", "type": 0, "allow": "0", "deny": CONNECT.to_string()}]},
            {"id": "16", "name": "Talks", "type": 13, "position": 1},
        ],
    });
    let server = server(&guild).unwrap();
    assert_eq!(server.rules_channel.as_deref(), Some("11"));
    assert_eq!(server.afk_channel.as_deref(), Some("15"));
    let channel = |id: &str| server.channel(id).unwrap();
    assert!(channel("12").announcement && channel("12").nsfw);
    assert!(channel("13").media && !channel("13").nsfw);
    assert!(channel("16").stage);
    let private: Vec<_> = ["11", "12", "13", "14", "15", "16"]
        .into_iter()
        .filter(|id| server.private(channel(id)))
        .collect();
    assert_eq!(
        private,
        ["14", "15"],
        "@everyone may not see staff, nor connect to Lounge"
    );
}

#[test]
fn channels_with_the_same_readers_share_a_list() {
    let overwrite = |id: &str, allow: u64, deny: u64| Overwrite {
        id: id.into(),
        member: false,
        allow,
        deny,
    };
    let channel = |id: &str, overwrites: Vec<Overwrite>| Channel {
        id: id.into(),
        overwrites: overwrites.into(),
        ..Default::default()
    };
    let mut server = Server {
        id: "10".into(),
        roles: HashMap::from([("10".into(), VIEW_CHANNEL)]).into(),
        text_channels: vec![
            channel("1", vec![]),
            // Only sending is changed: the readers stay everyone.
            channel("2", vec![overwrite("10", 0, SEND_MESSAGES)]),
            // Letting a role see what everyone sees changes nothing.
            channel("5", vec![overwrite("30", VIEW_CHANNEL, 0)]),
            // Hiding it from a role does.
            channel("6", vec![overwrite("10", 0, VIEW_CHANNEL)]),
            channel(
                "3",
                vec![
                    overwrite("10", 0, VIEW_CHANNEL),
                    overwrite("30", VIEW_CHANNEL, 0),
                ],
            ),
            channel(
                "4",
                vec![
                    overwrite("30", VIEW_CHANNEL, 0),
                    overwrite("10", 0, VIEW_CHANNEL),
                ],
            ),
        ],
        ..Default::default()
    };
    assert_eq!(server.readers("1"), "everyone");
    assert_eq!(server.readers("2"), "everyone");
    assert_eq!(server.readers("5"), "everyone");
    // Discord's ids: the hashes of "allow:30,deny:10" and "deny:10".
    assert_eq!(server.readers("3"), "3643570923");
    assert_eq!(server.readers("3"), server.readers("4"));
    assert_eq!(server.readers("6"), "3007946959");
    assert_ne!(
        server.readers("9"),
        server.readers("1"),
        "unknown channels share nothing"
    );
    // Where @everyone sees nothing, a role's overwrite is the list.
    server.roles = HashMap::from([("10".into(), 0)]).into();
    assert_eq!(server.readers("5"), murmur3(b"allow:30").to_string());
}

#[test]
fn hashes_as_discords_client_does() {
    for (text, hash) in [
        ("", 0),
        ("a", 1_009_084_850),
        ("ab", 2_613_040_991),
        ("abc", 3_017_643_002),
        ("hello", 613_153_351),
    ] {
        assert_eq!(murmur3(text.as_bytes()), hash, "{text:?}");
    }
}

#[test]
fn a_server_counts_its_events_that_have_not_ended() {
    let event = |id: &str, start: &str, status: u64| {
        json!({"id": id, "name": id, "scheduled_start_time": start, "status": status,
            "entity_metadata": {"location": "Here"}, "user_count": 3})
    };
    let mut server = Server {
        events: Arc::new(scheduled_events(&json!([
            event("b", "2026-11-02T10:00:00+00:00", 1),
            event("a", "2026-11-01T10:00:00+00:00", 2),
            event("done", "2026-10-01T10:00:00+00:00", 3),
            event("off", "2026-10-02T10:00:00+00:00", 4),
        ]))),
        ..Default::default()
    };
    let ids = |server: &Server| {
        server
            .events
            .iter()
            .map(|e| e.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&server), ["a", "b"], "soonest first, only live ones");
    assert_eq!(server.events[0].location.as_deref(), Some("Here"));
    assert_eq!(server.events[0].interested, 3);
    let new = ScheduledEvent::parse(&event("c", "2026-11-01T12:00:00+00:00", 1)).unwrap();
    server.put_event(new, false);
    assert_eq!(ids(&server), ["a", "c", "b"]);
    let gone = ScheduledEvent::parse(&event("a", "2026-11-01T10:00:00+00:00", 2)).unwrap();
    server.put_event(gone, true);
    assert_eq!(ids(&server), ["c", "b"]);
    let ended = ScheduledEvent::parse(&event("c", "2026-11-01T12:00:00+00:00", 3)).unwrap();
    server.put_event(ended, false);
    assert_eq!(ids(&server), ["b"], "one that ended no longer counts");
}
