use super::*;

#[test]
fn rejects_invalid_server_ids_when_writing_settings() {
    let entry = Folder {
        servers: vec!["42".into(), "not-a-server-id".into()],
        ..Folder::default()
    };
    assert!(write_server_list(&[entry]).is_err());
}

#[test]
fn reads_the_server_list_with_its_folders() {
    let folder = |id: &str, name: Option<&str>, color, servers: &[&str]| Folder {
        id: id.into(),
        name: name.map(Into::into),
        color,
        servers: servers.iter().map(|&id| id.into()).collect(),
    };
    let written = write_server_list(&[
        folder("", None, None, &["30"]),
        folder("7", Some("Games"), Some(0x5865f2), &["10", "40"]),
        folder("8", Some(" "), None, &["20"]),
    ])
    .unwrap();
    let list = server_list(&written).unwrap();
    assert_eq!(list.order, ["30", "10", "40", "20"]);
    assert_eq!(
        list.folders,
        [
            folder("7", Some("Games"), Some(0x5865f2), &["10", "40"]),
            // A blank name counts as none; a folder of one is still a folder.
            folder("8", None, None, &["20"]),
        ]
    );
    // Settings that leave the list out don't empty it.
    assert_eq!(server_list(&status_only("idle")), None);
}

/// Settings holding a status written over none.
#[test]
fn dropping_servers_creates_and_updates_folders() {
    let file = |current: &str, joined: [&str; 4], server, target, folder, before| {
        file_server(
            &server_list(current).unwrap(),
            joined.into_iter(),
            server,
            false,
            target,
            folder,
            before,
        )
    };
    let named = Folder {
        id: "42".into(),
        name: Some("Friends".into()),
        color: Some(0x112233),
        servers: vec!["1".into()],
    };
    let current = write_server_list(std::slice::from_ref(&named)).unwrap();
    let joined = ["2", "3", "4", "1"];
    let created = file(&current, joined, "2", "3", false, None).unwrap();
    let list = server_list(&created).unwrap();
    assert_eq!(list.order, ["3", "2", "4", "1"]);
    assert_eq!(list.folders[0].servers, ["3", "2"]);
    assert_eq!(list.folders[1], named);

    let changed = file(&created, joined, "1", &list.folders[0].id, true, None).unwrap();
    let list = server_list(&changed).unwrap();
    assert_eq!(list.order, ["3", "2", "1", "4"]);
    assert_eq!(list.folders.len(), 1);
    assert_eq!(list.folders[0].servers, ["3", "2", "1"]);
    assert!(file(&changed, joined, "1", "2", false, None).is_none());

    let folder_id = &list.folders[0].id;
    let moved = file(&changed, joined, "2", folder_id, true, Some(true)).unwrap();
    let list = server_list(&moved).unwrap();
    assert_eq!(list.order, ["2", "3", "1", "4"]);
    assert_eq!(list.folders[0].servers, ["3", "1"]);

    let moved = file(&moved, joined, "1", "3", false, Some(true)).unwrap();
    assert_eq!(server_list(&moved).unwrap().folders[0].servers, ["1", "3"]);
}

#[test]
fn moving_a_folder_keeps_its_id_metadata_and_servers() {
    let folder = Folder {
        id: "42".into(),
        name: Some("Friends".into()),
        color: Some(0x112233),
        servers: vec!["1".into(), "2".into()],
    };
    let other = Folder {
        id: "43".into(),
        servers: vec!["4".into(), "5".into()],
        ..Folder::default()
    };
    let list = ServerList {
        order: ["1", "2", "3", "4", "5"].map(str::to_owned).into(),
        folders: vec![folder.clone(), other.clone()],
    };
    let patch = file_server(&list, [].into_iter(), "42", true, "43", true, Some(false)).unwrap();
    let moved = server_list(&patch).unwrap();
    assert_eq!(moved.order, ["3", "4", "5", "1", "2"]);
    assert_eq!(moved.folders, [other, folder]);

    assert!(file_server(&list, [].into_iter(), "42", true, "2", false, Some(false)).is_none());
    assert!(file_server(&list, [].into_iter(), "42", true, "43", true, None).is_none());
}

#[test]
fn a_folder_takes_a_name_and_a_colour_and_the_rest_stay() {
    let folder = Folder {
        id: "42".into(),
        servers: vec!["1".into(), "2".into()],
        ..Folder::default()
    };
    let list = ServerList {
        order: ["1", "2", "3"].map(str::to_owned).into(),
        folders: vec![folder.clone()],
    };
    let edit = |folder, name, color| edit_folder(&list, ["9"].into_iter(), folder, name, color);
    let edited = server_list(&edit("42", Some("Friends"), Some(0x112233)).unwrap()).unwrap();
    assert_eq!(edited.order, ["9", "1", "2", "3"]);
    assert_eq!(
        edited.folders,
        [Folder {
            name: Some("Friends".into()),
            color: Some(0x112233),
            ..folder
        }]
    );
    assert!(edit("42", None, None).is_none(), "nothing changed");
    assert!(edit("7", Some("Gone"), None).is_none());
    assert!(edit("", Some("No folder"), None).is_none());
}

fn status_only(status: &str) -> String {
    encode_status(&write_status(&[], status, 1))
}

fn custom_only(custom: Option<&CustomStatus>) -> String {
    encode_status(&write_custom(&[], custom, 1))
}

#[test]
fn reads_and_writes_the_custom_status() {
    let status = CustomStatus {
        text: "Fixing the bridge".into(),
        emoji_name: Some("pog".into()),
        emoji_id: Some("1400000000000000300".into()),
        expires_at_ms: Some(1_791_300_000_000),
    };
    let written = custom_only(Some(&status));
    assert_eq!(
        read(&written),
        StatusSettings {
            status: None,
            custom: Some(Some(status)),
            afk_timeout: None,
            show_game: None,
            nsfw_commands_in_dms: None,
        }
    );
    assert_eq!(read(&custom_only(None)).custom, Some(None));
    assert_eq!(
        read(&status_only("idle")),
        StatusSettings {
            status: Some("idle".into()),
            custom: Some(None),
            afk_timeout: None,
            show_game: None,
            nsfw_commands_in_dms: None,
        },
        "the status comes whole: none in it is none"
    );
    // Other settings around it, and a status, are read past and read.
    let mut settings = Vec::new();
    put_bytes(&mut settings, 1, b"\x08\x01");
    put_varint(&mut settings, 6 << 3 | VARINT);
    put_varint(&mut settings, 300);
    let mut inner = Vec::new();
    let mut wrapper = Vec::new();
    put_bytes(&mut wrapper, 1, b"dnd");
    put_bytes(&mut inner, STATUS_STATUS, &wrapper);
    put_fixed64(&mut inner, 4, 9);
    put_bytes(&mut settings, STATUS, &inner);
    let read = read(&base64::engine::general_purpose::STANDARD.encode(settings));
    assert_eq!(read.status.as_deref(), Some("dnd"));
    assert_eq!(
        read.custom,
        Some(None),
        "a status without a custom status clears it, as another device's clearing does"
    );
    assert_eq!(super::read("not base64!"), StatusSettings::default());
}

#[test]
fn reads_and_writes_whether_the_game_shows() {
    let game = |shown| encode_status(&write_show_game(&[], shown));
    assert_eq!(read(&game(false)).show_game, Some(false));
    assert_eq!(read(&game(true)).show_game, Some(true));
    assert_eq!(read(&status_only("idle")).show_game, None);
}

#[test]
fn each_write_keeps_the_rest_of_the_status() {
    let custom = CustomStatus {
        text: "away for lunch".into(),
        ..CustomStatus::default()
    };
    // The account's status: Do Not Disturb, set at 5 for a while, and a
    // field Icebreak doesn't know.
    let mut current = Vec::new();
    put_bytes(&mut current, STATUS_STATUS, b"\x0a\x03dnd");
    put_fixed64(&mut current, STATUS_EXPIRES, 9);
    put_bytes(&mut current, STATUS_CREATED, b"\x08\x05");
    put_bytes(&mut current, 9, b"kept");
    let has = |status: &[u8], number: u64| fields(status).any(|(field, _)| field == number);

    let written = write_custom(&current, Some(&custom), 100);
    let expected = StatusSettings {
        status: Some("dnd".into()),
        custom: Some(Some(custom)),
        afk_timeout: None,
        show_game: None,
        nsfw_commands_in_dms: None,
    };
    assert_eq!(read(&encode_status(&written)), expected);
    let data = base64::engine::general_purpose::STANDARD
        .decode(encode_status(&written))
        .unwrap();
    assert_eq!(
        fields(&data).map(|(number, _)| number).collect::<Vec<_>>(),
        [STATUS],
        "only the status goes, the rest stay as they are"
    );
    assert!(
        fields(&written)
            .any(|(number, value)| number == STATUS_EXPIRES && matches!(value, Field::Fixed64(9))),
        "the status still ends when it would"
    );
    assert!(
        has(&written, 9),
        "unknown fields stay, as the client keeps them"
    );
    assert!(
        fields(message(&written, STATUS_CUSTOM).unwrap())
            .any(|(number, value)| number == CUSTOM_CREATED
                && matches!(value, Field::Fixed64(100))),
        "a custom status says when it was set"
    );

    let written = write_show_game(&written, false);
    assert_eq!(
        read(&encode_status(&written)),
        StatusSettings {
            show_game: Some(false),
            ..expected.clone()
        }
    );

    // The same status again keeps when it was set; another is set now
    // and stays until changed.
    let same = write_status(&written, "dnd", 200);
    assert_eq!(message(&same, STATUS_CREATED), Some(&b"\x08\x05"[..]));
    let written = write_status(&written, "idle", 200);
    assert_eq!(
        read(&encode_status(&written)),
        StatusSettings {
            status: Some("idle".into()),
            show_game: Some(false),
            ..expected
        }
    );
    assert!(
        !has(&written, STATUS_EXPIRES),
        "a new status stays until changed"
    );
    assert_eq!(
        message(&written, STATUS_CREATED),
        Some(&b"\x08\xc8\x01"[..]),
        "and says when it was set"
    );

    // A cleared custom status is left out, as the client clears it.
    let cleared = write_custom(&written, None, 300);
    assert!(!has(&cleared, STATUS_CUSTOM));
    assert_eq!(read(&encode_status(&cleared)).custom, Some(None));
}

#[test]
fn reads_whether_age_restricted_commands_are_offered_in_dms() {
    let encoded = |on: bool| {
        let mut wrapper = Vec::new();
        if on {
            put_varint(&mut wrapper, 1 << 3 | VARINT);
            put_varint(&mut wrapper, 1);
        }
        let mut text = Vec::new();
        put_bytes(&mut text, VIEW_NSFW_COMMANDS, &wrapper);
        let mut settings = Vec::new();
        put_bytes(&mut settings, TEXT_AND_IMAGES, &text);
        base64::engine::general_purpose::STANDARD.encode(settings)
    };
    assert_eq!(read(&encoded(true)).nsfw_commands_in_dms, Some(true));
    assert_eq!(read(&encoded(false)).nsfw_commands_in_dms, Some(false));
    assert_eq!(read(&status_only("idle")).nsfw_commands_in_dms, None);
}

#[test]
fn reads_the_server_order_with_folders_in_place() {
    let packed = |ids: &[u64]| {
        ids.iter()
            .flat_map(|id| id.to_le_bytes())
            .collect::<Vec<_>>()
    };
    let mut folders = Vec::new();
    // A server on its own, a folder of two, then one written unpacked.
    let mut folder = Vec::new();
    put_bytes(&mut folder, FOLDER_GUILDS, &packed(&[30]));
    put_bytes(&mut folders, FOLDERS, &folder);
    let mut folder = Vec::new();
    put_bytes(&mut folder, FOLDER_GUILDS, &packed(&[10, 20]));
    put_bytes(&mut folder, 3, b"\x0a\x05Games");
    put_bytes(&mut folders, FOLDERS, &folder);
    let mut folder = Vec::new();
    put_fixed64(&mut folder, FOLDER_GUILDS, 5);
    put_bytes(&mut folders, FOLDERS, &folder);
    put_bytes(&mut folders, GUILD_POSITIONS, &packed(&[1, 2]));
    let mut settings = Vec::new();
    put_bytes(&mut settings, STATUS, b"");
    put_bytes(&mut settings, GUILD_FOLDERS, &folders);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&settings);
    assert_eq!(
        server_list(&encoded).unwrap().order,
        ["30", "10", "20", "5"]
    );

    // Older settings keep only the flat order.
    let mut folders = Vec::new();
    put_bytes(&mut folders, GUILD_POSITIONS, &packed(&[2, 1]));
    let mut settings = Vec::new();
    put_bytes(&mut settings, GUILD_FOLDERS, &folders);
    let encoded = base64::engine::general_purpose::STANDARD.encode(&settings);
    assert_eq!(server_list(&encoded).unwrap().order, ["2", "1"]);
    assert_eq!(server_list(&custom_only(None)), None);
}

#[test]
fn presence_carries_the_custom_status_until_it_ends() {
    let status = CustomStatus {
        text: "Away".into(),
        emoji_name: Some("🌙".into()),
        emoji_id: None,
        expires_at_ms: Some(2_000),
    };
    let shown = presence("idle", Some(&status), 1_000, Away::default());
    assert_eq!(shown["status"], "idle");
    assert_eq!(
        shown["activities"],
        json!([{"type": 4, "name": "Custom Status", "state": "Away",
            "emoji": {"name": "🌙", "id": null, "animated": false}}])
    );
    assert_eq!(
        presence("online", Some(&status), 2_000, Away::default())["activities"],
        json!([])
    );
}

#[test]
fn a_session_nobody_uses_goes_afk_then_idle_as_the_web_client_does() {
    const MINUTE: u64 = 60_000;
    let since = 1_000_000;
    let at = |minutes: u64, show_idle| {
        Away::after(Some(since), 60, show_idle, None, since + minutes * MINUTE)
    };
    assert_eq!(
        Away::after(None, 60, true, None, since),
        (Away::default(), None)
    );
    assert_eq!(at(0, true), (Away::default(), Some(since + MINUTE)));
    let afk = Away {
        afk: true,
        idle_since: None,
    };
    assert_eq!(at(1, true), (afk, Some(since + 10 * MINUTE)));
    let idle = Away {
        afk: true,
        idle_since: Some(since),
    };
    assert_eq!(at(10, true), (idle, None));
    assert_eq!(at(10, false), (afk, None), "never idle when that's off");
    // A long AFK timeout still goes AFK at 10 minutes.
    assert_eq!(
        Away::after(Some(since), 3600, true, None, since + 10 * MINUTE).0,
        idle
    );
    // A plugin's own idle delay: two minutes shows idle at two, and 0
    // never does.
    assert_eq!(
        Away::after(Some(since), 60, true, Some(2 * MINUTE), since + 2 * MINUTE).0,
        idle
    );
    assert_eq!(
        Away::after(Some(since), 60, true, Some(2 * MINUTE), since + MINUTE),
        (afk, Some(since + 2 * MINUTE))
    );
    assert_eq!(
        Away::after(Some(since), 60, true, Some(0), since + 60 * MINUTE),
        (afk, None),
        "never idle at 0"
    );

    let shown = presence("online", None, 0, idle);
    assert_eq!(
        (&shown["status"], &shown["since"], &shown["afk"]),
        (&json!("idle"), &json!(since), &json!(true))
    );
    let shown = presence("online", None, 0, afk);
    assert_eq!(
        (&shown["status"], &shown["since"]),
        (&json!("online"), &json!(0))
    );
    assert_eq!(presence("dnd", None, 0, idle)["status"], "dnd");
}

#[test]
fn reads_the_afk_timeout() {
    // voice_and_video { afk_timeout { value: 300 } }
    let mut wrapper = Vec::new();
    wrapper.extend([1 << 3, 0xac, 0x02]);
    let mut voice = Vec::new();
    put_bytes(&mut voice, VOICE_AFK_TIMEOUT, &wrapper);
    let mut settings = Vec::new();
    put_bytes(&mut settings, VOICE_AND_VIDEO, &voice);
    let encoded = base64::engine::general_purpose::STANDARD.encode(settings);
    assert_eq!(read(&encoded).afk_timeout, Some(300));
    assert_eq!(read(&status_only("dnd")).afk_timeout, None);
}

#[test]
fn server_privacy_round_trips_and_preserves_other_fields() {
    // Seed privacy with default_guilds_restricted (field 4 = true) and another
    // server (99) already restricted for DMs.
    let mut initial = Vec::new();
    put_varint(&mut initial, (4 << 3) | VARINT);
    put_varint(&mut initial, 1);
    put_bytes(
        &mut initial,
        PRIVACY_RESTRICTED_GUILDS,
        &99u64.to_le_bytes(),
    );

    let updated = write_server_privacy(
        &initial,
        "10",
        ServerPrivacy {
            direct_messages: false,
            message_requests: false,
            activity_status: false,
            activity_joining: true,
        },
    );
    let encoded = encode_privacy(&updated);
    let parsed = read_privacy(&encoded).expect("privacy settings");
    assert_eq!(parsed.restricted_guilds, ["99", "10"]);
    assert_eq!(parsed.message_request_restricted_guilds, ["10"]);
    assert_eq!(parsed.activity_restricted_guilds, ["10"]);
    assert!(parsed.activity_joining_restricted_guilds.is_empty());
    assert_eq!(
        parsed.for_server("10"),
        ServerPrivacy {
            direct_messages: false,
            message_requests: false,
            activity_status: false,
            activity_joining: true,
        }
    );
    assert_eq!(
        parsed.for_server("99"),
        ServerPrivacy {
            direct_messages: false,
            ..ServerPrivacy::default()
        }
    );
    // Unknown/unrelated field 4 stays intact.
    let raw = privacy_field(&encoded).expect("raw privacy");
    assert!(
        fields(&raw).any(|(n, v)| n == 4 && matches!(v, Field::Varint(1))),
        "preserved unrelated privacy field"
    );

    // Re-enabling everything for server 10 removes it while keeping server 99.
    let restored = write_server_privacy(&raw, "10", ServerPrivacy::default());
    let parsed = read_privacy(&encode_privacy(&restored)).expect("restored");
    assert_eq!(parsed.restricted_guilds, ["99"]);
    assert!(parsed.message_request_restricted_guilds.is_empty());
    assert!(parsed.activity_restricted_guilds.is_empty());
    assert_eq!(parsed.for_server("10"), ServerPrivacy::default());
}
