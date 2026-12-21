use serde_json::json;

use super::*;

fn member(id: &str, name: &str) -> Value {
    json!({"member": {"user": {"id": id, "username": name}, "roles": [], "nick": null}})
}

#[test]
fn shows_custom_status_before_activities() {
    assert_eq!(
        activity(&json!([
            {"type": 0, "name": "Factorio"},
            {"type": 4, "name": "Custom Status", "state": "brb", "emoji": {"name": "☕", "id": null}},
        ])),
        Some("☕ brb".into())
    );
    assert_eq!(
        activity(&json!([{"type": 4, "state": "hi", "emoji": {"name": "pog", "id": "5"}}])),
        Some("<:pog:5> hi".into())
    );
    assert_eq!(
        activity(&json!([{"type": 4, "emoji": {"name": "party", "id": "6", "animated": true}}])),
        Some("<a:party:6>".into()),
        "a custom emoji alone is a status"
    );
    assert_eq!(
        activity(&json!([{"type": 2, "name": "Spotify"}])),
        Some("Listening to Spotify".into())
    );
    assert_eq!(activity(&json!([])), None);
}

#[test]
fn takes_the_custom_emoji_off_a_status() {
    let (emoji, words) = status_emoji("<:pog:5> back soon").expect("an emoji");
    assert_eq!(
        (emoji.name.as_str(), emoji.id.as_str(), words),
        ("pog", "5", "back soon")
    );
    let (emoji, words) = status_emoji("<a:party:6>").expect("an emoji");
    assert!(emoji.animated);
    assert_eq!(words, "");
    assert_eq!(status_emoji("☕ brb"), None);
    assert_eq!(status_emoji("<3 you"), None);
}

#[test]
fn marks_who_is_online_only_on_a_phone() {
    let parse = |status: &str, clients: Value| {
        Presence::parse(&json!({"status": status, "client_status": clients}))
    };
    assert_eq!(
        parse("online", json!({"mobile": "online"})),
        Presence::Mobile
    );
    assert_eq!(
        parse("online", json!({"mobile": "online", "desktop": "idle"})),
        Presence::Mobile,
        "the phone keeps them online"
    );
    assert_eq!(
        parse("online", json!({"mobile": "online", "desktop": "online"})),
        Presence::Online
    );
    assert_eq!(
        parse("online", json!({"mobile": "online", "web": "online"})),
        Presence::Online
    );
    assert_eq!(parse("idle", json!({"mobile": "idle"})), Presence::Idle);
    assert_eq!(
        Presence::parse(&json!({"status": "online"})),
        Presence::Online
    );
}

#[test]
fn follows_syncs_and_row_operations() {
    let mut names = Names::default();
    let mut list = MemberList::new("10".into(), "11".into(), "everyone".into());
    let server = Server {
        id: "10".into(),
        role_names: HashMap::from([("20".into(), "Mods".into())]).into(),
        role_colors: HashMap::from([("20".into(), (1, 0x3498db))]).into(),
        ..Default::default()
    };
    assert!(
        !list.apply(
            &json!({"guild_id": "10", "id": "123", "ops": [{"op": "SYNC", "range": [0, 99], "items": [member("9", "x")]}]}),
            &mut names,
            true,
        ),
        "another channel's list, as one shown before, is left out"
    );
    assert!(
        !list.apply(
            &json!({"guild_id": "10", "id": "everyone", "ops": [{"op": "UPDATE", "index": 0, "item": member("9", "x")}]}),
            &mut names,
            true,
        ),
        "an update before the sync means nothing"
    );
    assert!(!list.synced());
    assert!(list.apply(
        &json!({
            "guild_id": "10", "id": "everyone", "member_count": 3,
            "groups": [{"id": "20", "count": 1}, {"id": "online", "count": 1}, {"id": "offline", "count": 1}],
            "ops": [{"op": "SYNC", "range": [0, 99], "items": [
                {"group": {"id": "20", "count": 1}},
                {"member": {"user": {"id": "1", "username": "ann"}, "roles": ["20"],
                            "premium_since": "2024-03-03T12:00:00+00:00",
                            "presence": {"status": "dnd", "activities": [{"type": 0, "name": "Chess"}]}}},
                {"group": {"id": "online", "count": 1}}, member("2", "bob"),
                {"group": {"id": "offline", "count": 1}}, member("3", "cat"),
            ]}],
        }),
        &mut names,
        true,
    ));
    assert_eq!(list.count(), Some(3));
    let members = list.members(Some(&server), &names);
    let shown: Vec<_> = members
        .iter()
        .map(|member| (member.name.as_str(), member.group.as_str(), member.presence))
        .collect();
    assert_eq!(
        shown,
        [
            ("ann", "Mods — 1", Presence::DoNotDisturb),
            ("bob", "Online — 1", Presence::Offline),
            ("cat", "Offline — 1", Presence::Offline)
        ]
    );
    assert_eq!(members[0].color, Some(0x3498db));
    assert_eq!(
        (members[0].boosting_since, members[1].boosting_since),
        (Some(1_709_467_200_000), None),
        "Ann boosts the server"
    );
    assert_eq!(members[0].activity.as_deref(), Some("Playing Chess"));
    assert_eq!(members[1].color, None);
    assert!(list.presence(
        &json!({"guild_id": "10", "user": {"id": "2"}, "status": "idle", "activities": []})
    ));
    assert_eq!(
        list.members(Some(&server), &names)[1].presence,
        Presence::Idle
    );
    assert!(members[0].avatar.contains("/embed/avatars/"));

    // Cat comes online, above Bob; the empty offline group goes.
    assert!(list.apply(
        &json!({
            "guild_id": "10", "id": "everyone",
            "groups": [{"id": "20", "count": 1}, {"id": "online", "count": 2}],
            "ops": [
                {"op": "DELETE", "index": 5},
                {"op": "DELETE", "index": 4},
                {"op": "INSERT", "index": 3, "item": member("3", "cat")},
                {"op": "UPDATE", "index": 2, "item": {"group": {"id": "online", "count": 2}}},
            ],
        }),
        &mut names,
        true,
    ));
    let names_shown: Vec<_> = list
        .members(Some(&server), &names)
        .into_iter()
        .map(|member| (member.name, member.group))
        .collect();
    assert_eq!(
        names_shown,
        [
            ("ann".to_owned(), "Mods — 1".to_owned()),
            ("cat".to_owned(), "Online — 2".to_owned()),
            ("bob".to_owned(), "Online — 2".to_owned())
        ]
    );
    // Icebreak subscribes to another channel's list: Discord stops sending
    // this one, whose rows stay to show it again.
    assert!(list.apply(
        &json!({"guild_id": "10", "id": "everyone", "ops": [{"op": "INVALIDATE", "range": [0, 99]}]}),
        &mut names,
        false,
    ));
    let kept = list.members(Some(&server), &names);
    assert_eq!(kept.len(), 3);
    assert_eq!(kept[1].group, "Online — 2", "the groups' sizes stay");
}

#[test]
fn asks_for_the_ranges_in_view_as_discords_client_does() {
    assert_eq!(ranges(0, 20), [[0, 99]]);
    assert_eq!(ranges(90, 110), [[0, 99], [100, 199]]);
    assert_eq!(ranges(450, 470), [[0, 99], [400, 499]]);
    assert_eq!(ranges(495, 515), [[0, 99], [400, 499], [500, 599]]);
    assert_eq!(ranges(1000, 1006), [[0, 99], [900, 999], [1000, 1099]]);
}

#[test]
fn sizes_the_list_to_its_full_count_and_lets_go_of_rows_scrolled_away() {
    let mut names = Names::default();
    let mut list = MemberList::new("10".into(), "11".into(), "everyone".into());
    let people = |from: usize, to: usize| -> Vec<Value> {
        (from..to)
            .map(|n| member(&(1000 + n).to_string(), &format!("m{n}")))
            .collect()
    };
    let mut first = vec![json!({"group": {"id": "online", "count": 300}})];
    first.extend(people(0, 99));
    assert!(list.apply(
        &json!({
            "guild_id": "10", "id": "everyone", "member_count": 300,
            "groups": [{"id": "online", "count": 300}],
            "ops": [{"op": "SYNC", "range": [0, 99], "items": first}],
        }),
        &mut names,
        true,
    ));
    let (members, rows) = list.listing(None, &names);
    let rows = rows.expect("Discord said the groups");
    assert_eq!(members.len(), 99);
    assert_eq!(rows.total, 301, "a heading and 300 members");
    assert_eq!(rows.headings, [(0, "Online — 300".into(), None)]);
    assert_eq!(rows.members, (1..100).collect::<Vec<_>>());

    // Scrolled down: rows 200 to 299 come, 100 to 199 stay unsent.
    assert!(list.apply(
        &json!({
            "guild_id": "10", "id": "everyone",
            "groups": [{"id": "online", "count": 300}],
            "ops": [{"op": "SYNC", "range": [200, 299], "items": people(199, 299)}],
        }),
        &mut names,
        true,
    ));
    let (members, rows) = list.listing(None, &names);
    let rows = rows.unwrap();
    assert_eq!(members.len(), 199);
    assert_eq!(rows.members[99], 200);
    assert_eq!(members[99].name, "m199");
    assert_eq!(members[99].group, "Online — 300");
    assert!(list.lists("1199"));

    // Back up: Discord stops sending them, and the list lets them go.
    assert!(list.apply(
        &json!({"guild_id": "10", "id": "everyone", "ops": [{"op": "INVALIDATE", "range": [200, 299]}]}),
        &mut names,
        true,
    ));
    let (members, rows) = list.listing(None, &names);
    assert_eq!(members.len(), 99);
    assert_eq!(rows.unwrap().total, 301);
    assert!(!list.lists("1199"));
    assert_eq!(list.rows.len(), 100);

    // A list kept for later keeps its first range alone.
    assert!(list.apply(
        &json!({
            "guild_id": "10", "id": "everyone",
            "ops": [{"op": "SYNC", "range": [200, 299], "items": people(199, 299)}],
        }),
        &mut names,
        true,
    ));
    let kept = list.first_range();
    assert_eq!(kept.rows.len(), 100);
    assert!(!kept.lists("1199") && kept.lists("1000"));
    assert_eq!(kept.listing(None, &names).1.unwrap().total, 301);
}
