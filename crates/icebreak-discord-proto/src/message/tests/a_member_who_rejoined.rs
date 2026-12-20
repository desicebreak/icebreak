use super::*;

#[test]
pub(super) fn a_member_who_rejoined_has_no_join_time_to_be_new_by() {
    let mut names = Names::default();
    let member = |user: &str, flags: u64| {
        json!({"user": {"id": user, "username": user},
               "joined_at": "2026-11-18T12:00:00.000000+00:00", "flags": flags})
    };
    names.learn_member("10", &member("1", 0));
    names.learn_member("10", &member("2", 1));
    assert!(names.joined_at("10", "1").is_some());
    assert_eq!(names.joined_at("10", "2"), None, "DID_REJOIN");
}

#[test]
pub(super) fn learns_the_author_a_reply_quotes() {
    let mut names = Names::default();
    names.learn_message(
        None,
        &json!({
            "id": "1", "type": 19, "author": {"id": "1", "username": "me"},
            "referenced_message": {
                "id": "9", "author": {"id": "2", "username": "ann", "avatar": "abc"},
                "content": "hello",
            },
        }),
    );
    assert!(
        names
            .avatar(None, "2")
            .ends_with("/avatars/2/abc.png?size=128")
    );
}

#[test]
pub(super) fn someone_new_posting_keeps_the_names_version() {
    let mut names = Names::default();
    let post = |nick: Option<&str>| {
        json!({
            "author": {"id": "7", "username": "ann", "global_name": "Ann", "avatar": "a"},
            "member": {"roles": ["30"], "nick": nick},
            "mentions": [{"id": "8", "username": "bo", "member": {"roles": ["31"]}}],
        })
    };
    names.learn_message(Some("10"), &post(None));
    assert_eq!(names.version(), 0);
    assert_eq!(names.roles("10", "7"), ["30"]);
    assert_eq!(names.roles("10", "8"), ["31"]);
    names.learn_message(Some("10"), &post(None));
    assert_eq!(names.version(), 0);
    // What they're shown by changing does.
    names.learn_message(Some("10"), &post(Some("Annie")));
    assert_eq!(names.version(), 1);
    assert_eq!(names.name("10", "7"), Some("Annie"));
}

#[test]
pub(super) fn prefers_server_avatars() {
    let mut names = Names::default();
    names.learn_user(&json!({"id": "2", "username": "ann", "avatar": "abc"}));
    names.learn_member("10", &json!({"user_id": "2", "avatar": "def"}));
    assert!(
        names
            .avatar(None, "2")
            .ends_with("/avatars/2/abc.png?size=128")
    );
    assert!(
        names
            .avatar(Some("10"), "2")
            .ends_with("/guilds/10/users/2/avatars/def.png?size=128")
    );
    assert!(
        names
            .avatar(Some("11"), "2")
            .ends_with("/avatars/2/abc.png?size=128")
    );
    // A mention without the avatar keeps it; null removes it.
    names.learn_user(&json!({"id": "2", "username": "ann"}));
    assert!(names.avatar(None, "2").contains("/avatars/2/"));
    names.learn_user(&json!({"id": "2", "username": "ann", "avatar": null}));
    assert!(names.avatar(None, "2").contains("/embed/avatars/"));
}

#[test]
pub(super) fn reads_iso_times() {
    assert_eq!(iso_ms("2026-10-06T14:05:00+00:00"), Some(1_791_295_500_000));
    assert_eq!(iso_ms("2026-10-06T14:05:00.25Z"), Some(1_791_295_500_250));
    assert_eq!(
        iso_ms("2026-10-06T16:05:00.000000+02:00"),
        Some(1_791_295_500_000)
    );
    assert_eq!(iso_ms("soon"), None);
    assert_eq!(
        snowflake_ms(&snowflake_at(1_791_295_500_000).to_string()),
        1_791_295_500_000
    );
}

#[test]
pub(super) fn renders_mentions_emoji_and_times() {
    let mut names = Names::default();
    names.learn_message(
        Some("10"),
        &json!({
            "author": {"id": "1", "username": "me"},
            "mentions": [{"id": "2", "username": "ann", "global_name": "Ann", "member": {"nick": "Annie"}}],
        }),
    );
    let server = Server {
        id: "10".into(),
        role_names: HashMap::from([("30".into(), "Mods".into())]).into(),
        text_channels: vec![ready::Channel {
            id: "11".into(),
            name: "general".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        names.render(
            Some(&server),
            "<@2> <@!1> <@&30> in <#11> <:pog:5> <a:dance:6> <t:1791295500:t> <@9> a < b"
        ),
        format!(
            "@Annie @me @Mods in #general :pog: :dance: {} @Discord user a < b",
            local(1_791_295_500).format("%H:%M")
        )
    );
    assert_eq!(
        custom_emoji("<:pog:5> <a:dance:6> <:pog:5> <@2> <:bad:x> `<:x:>`"),
        [
            CustomEmoji {
                name: "pog".into(),
                id: "5".into(),
                animated: false
            },
            CustomEmoji {
                name: "dance".into(),
                id: "6".into(),
                animated: true
            },
        ]
    );
    assert!(names.knows_member("10", "2") && !names.knows_member("10", "1"));
    let text = |tag: &str| names.tag_text(Some(&server), tag);
    assert_eq!(text("@2").as_deref(), Some("@Annie"));
    assert_eq!(text("@&30").as_deref(), Some("@Mods"));
    assert_eq!(text("#11").as_deref(), Some("#general"));
    // A channel the server doesn't list shows as a channel, and opens nothing.
    assert_eq!(text("#99").as_deref(), Some("#channel"));
    assert_eq!(text("@everyone").as_deref(), Some("@everyone"));
    assert_eq!(
        text("/airhorn:816437322781949972").as_deref(),
        Some("/airhorn")
    );
    assert_eq!(
        text("/airhorn sub:816437322781949972").as_deref(),
        Some("/airhorn sub")
    );
    assert_eq!(text("id:customize").as_deref(), Some("Customize Community"));
    assert_eq!(text("id:linked-roles:5").as_deref(), Some("Linked Roles"));
    assert_eq!(text("id:nothing"), None);
    assert_eq!(text("@x"), None);
    names.learn_member("10", &json!({"user_id": "2", "roles": ["30"]}));
    names.learn_member("10", &json!({"user_id": "3", "roles": ["31"]}));
    assert_eq!(names.members_with_role("10", "30"), ["2"]);
}

#[test]
pub(super) fn the_version_changes_only_with_what_names_show() {
    let mut names = Names::default();
    let ann = json!({"id": "2", "username": "ann", "avatar": "abc"});
    names.learn_user(&ann);
    let learned = names.version();
    assert_eq!(learned, 0, "someone new changes nothing shown");
    names.learn_user(&ann);
    names.learn_member("10", &json!({"user": ann, "nick": null, "roles": []}));
    let member = names.version();
    assert!(
        member > learned,
        "a server profile, though without a nickname"
    );
    names.learn_member("10", &json!({"user": ann, "nick": null, "roles": []}));
    assert_eq!(names.version(), member, "the same again");
    names.learn_member("10", &json!({"user_id": "2", "nick": "Annie", "roles": []}));
    assert!(names.version() > member, "a nickname");
}

#[test]
pub(super) fn learns_decorations_nameplates_and_styles_and_keeps_them_over_partial_users() {
    let mut names = Names::default();
    let ann = json!({
        "id": "2", "username": "ann",
        "avatar_decoration_data": {"asset": "a_x", "sku_id": "77", "expires_at": null},
        "collectibles": {"nameplate": {"sku_id": "88", "asset": "nameplates/x/",
                                       "label": "X", "palette": "teal"}},
        "display_name_styles": {"font_id": 3, "effect_id": 2, "colors": [16711680, 255]},
    });
    names.learn_user(&ann);
    assert!(
        names
            .decoration(None, "2")
            .unwrap()
            .ends_with("/collectibles-shop/77/static")
    );
    let plate = names.nameplate(None, "2").unwrap();
    assert_eq!(plate.colors, Some([0x086460, 0x7deed7]));
    assert!(plate.picture.ends_with("/collectibles-shop/88/static"));
    let style = names.style(None, "2").unwrap();
    assert_eq!((style.font, style.effect), (3, 2));
    assert_eq!(style.colors(), [0xff0000, 0x0000ff]);
    assert_eq!(names.decoration(None, "3"), None);
    // A partial user, such as a mention in a message, says nothing.
    names.learn_user(&json!({"id": "2", "username": "ann"}));
    assert!(names.decoration(None, "2").is_some() && names.nameplate(None, "2").is_some());
    assert!(names.style(None, "2").is_some());
    // They survive being saved and restored.
    let saved = serde_json::to_string(&names.saving()).unwrap();
    let restored = Names::restore(serde_json::from_str(&saved).unwrap());
    assert_eq!(restored.decoration(None, "2"), names.decoration(None, "2"));
    assert_eq!(restored.nameplate(None, "2"), names.nameplate(None, "2"));
    assert_eq!(restored.style(None, "2"), names.style(None, "2"));
    // Null takes them off; so does no nameplate among the collectibles.
    names.learn_user(
        &json!({"id": "2", "username": "ann", "avatar_decoration_data": null,
        "collectibles": {}, "display_name_styles": null}),
    );
    assert_eq!(names.decoration(None, "2"), None);
    assert_eq!(names.nameplate(None, "2"), None);
    assert_eq!(names.style(None, "2"), None);
}

#[test]
pub(super) fn what_a_member_equips_for_a_server_wins_there_alone() {
    let mut names = Names::default();
    names.learn_user(&json!({"id": "2", "username": "ann",
        "avatar_decoration_data": {"asset": "a", "sku_id": "77"},
        "display_name_styles": {"font_id": 11, "effect_id": 1, "colors": [1]}}));
    names.learn_member(
        "10",
        &json!({"user": {"id": "2", "username": "ann"}, "roles": [],
        "avatar_decoration_data": {"asset": "b", "sku_id": "78"},
        "collectibles": {"nameplate": {"sku_id": "90", "palette": "sky"}},
        "display_name_styles": {"font_id": 4, "effect_id": 3, "colors": [2]}}),
    );
    let ends = |url: Option<Arc<str>>, sku: &str| {
        url.is_some_and(|url| url.ends_with(&format!("/collectibles-shop/{sku}/static")))
    };
    assert!(
        ends(names.decoration(Some("10"), "2"), "78"),
        "the server's"
    );
    assert!(
        ends(names.decoration(Some("11"), "2"), "77"),
        "elsewhere, their own"
    );
    assert!(ends(names.decoration(None, "2"), "77"));
    assert_eq!(
        names.nameplate(Some("10"), "2").unwrap().colors,
        Some([0x0080b7, 0x56ccff])
    );
    assert_eq!(names.nameplate(Some("11"), "2"), None);
    assert_eq!(names.style(Some("10"), "2").unwrap().font, 4);
    assert_eq!(names.style(None, "2").unwrap().font, 11);
    // A member object that leaves them out changes nothing; null takes
    // the server's off, so their own show again.
    names.learn_member("10", &json!({"user_id": "2", "roles": []}));
    assert!(ends(names.decoration(Some("10"), "2"), "78"));
    let saved = serde_json::to_string(&names.saving()).unwrap();
    let restored = Names::restore(serde_json::from_str(&saved).unwrap());
    assert!(ends(restored.decoration(Some("10"), "2"), "78"));
    assert_eq!(
        restored.style(Some("10"), "2"),
        names.style(Some("10"), "2")
    );
    names.learn_member(
        "10",
        &json!({"user_id": "2", "roles": [],
        "avatar_decoration_data": null, "display_name_styles": null}),
    );
    assert!(ends(names.decoration(Some("10"), "2"), "77"));
    assert_eq!(names.style(Some("10"), "2").unwrap().font, 11);
    names.forget_member("10", "2");
    assert_eq!(names.nameplate(Some("10"), "2"), None);
}

#[test]
pub(super) fn forgets_those_learned_longest_ago_once_there_are_too_many() {
    let mut names = Names::default();
    let person = |n: usize| json!({"id": n.to_string(), "username": format!("p{n}")});
    names.learn_member(
        "10",
        &json!({"user": person(0), "nick": "Zero", "roles": []}),
    );
    names.learn_user(&person(1));
    for n in 2..=KEPT_PEOPLE {
        names.learn_user(&person(n));
        if n == KEPT_PEOPLE / 2 {
            // Shown, as in a member list, so kept.
            assert_eq!(names.name("10", "0"), Some("Zero"));
        }
    }
    let version = names.version();
    names.learn_user(&person(KEPT_PEOPLE + 1));
    assert_eq!(names.version(), version, "what was shown with them stays");
    assert!(names.seen.len() <= KEPT_PEOPLE * 3 / 4 + 1);
    assert_eq!(names.user_name("1"), None, "learned first");
    assert_eq!(names.name("10", "0"), Some("Zero"));
    assert!(names.knows_member("10", "0"));
    assert!(names.user_name(&KEPT_PEOPLE.to_string()).is_some());
    let saved = serde_json::to_vec(&names.saving()).unwrap();
    let restored = Names::restore(serde_json::from_slice(&saved).unwrap());
    assert_eq!(restored.users.len(), names.users.len());
}

#[test]
pub(super) fn knows_bots_from_any_full_user_object_and_keeps_them() {
    let mut names = Names::default();
    names.learn_user(&json!({"id": "2", "username": "helper", "bot": true}));
    names.learn_user(&json!({"id": "3", "username": "ann"}));
    // A partial user object says nothing of it.
    names.learn_member("10", &json!({"user": {"id": "2"}, "roles": []}));
    assert!(names.is_bot("2"));
    assert!(!names.is_bot("3"));
    let saved = serde_json::to_vec(&names.saving()).unwrap();
    let restored = Names::restore(serde_json::from_slice(&saved).unwrap());
    assert!(restored.is_bot("2"));
    names.learn_user(&json!({"id": "2", "username": "helper", "bot": false}));
    assert!(!names.is_bot("2"));
}

#[test]
pub(super) fn learns_server_tags_and_keeps_them_across_partial_objects() {
    let mut names = Names::default();
    let wears = |enabled: bool| {
        json!({"id": "2", "username": "ann", "primary_guild": {
            "identity_guild_id": "10", "identity_enabled": enabled,
            "tag": "CODE", "badge": "abc123"}})
    };
    names.learn_user(&wears(true));
    let tag = names.server_tag("2").unwrap();
    assert_eq!(&*tag.text, "CODE");
    assert_eq!(tag.guild, NonZeroU64::new(10), "its card opens its server");
    assert!(
        tag.badge
            .as_deref()
            .unwrap()
            .ends_with("/clan-badges/10/abc123.png?size=32")
    );
    assert_eq!(names.server_tag("3"), None);

    // A partial user object, as a mention's, says nothing of it.
    names.learn_user(&json!({"id": "2"}));
    assert!(names.server_tag("2").is_some());

    // It survives a restart.
    let saved = serde_json::to_vec(&names.saving()).unwrap();
    let restored = Names::restore(serde_json::from_slice(&saved).unwrap());
    assert_eq!(restored.server_tag("2"), names.server_tag("2"));
    // Names saved before tags kept their server still show them, without
    // it, until the next user objects bring it.
    let earlier = json!({
        "users": [], "nicknames": [], "members": [], "avatars": [],
        "member_avatars": [], "roles": [], "tags": [["2", "CODE", null]]});
    let mut restored = Names::restore(serde_json::from_value(earlier).unwrap());
    let old = restored.server_tag("2").expect("an older saved tag");
    assert_eq!((&*old.text, old.guild), ("CODE", None));
    restored.learn_user(&wears(true));
    assert_eq!(restored.server_tag("2"), names.server_tag("2"));

    // Leaving it off, or taking it away, removes it, and redraws them.
    let version = names.version();
    names.learn_user(&wears(false));
    assert_eq!(names.server_tag("2"), None);
    assert!(names.version() > version);
    names.learn_user(&wears(true));
    names.learn_user(&json!({"id": "2", "primary_guild": null}));
    assert_eq!(names.server_tag("2"), None);

    // Nor does one who hasn't taken up their server's changed tag wear it.
    names.learn_user(&wears(true));
    names.learn_user(&json!({"id": "2", "primary_guild": {
        "identity_guild_id": "10", "identity_enabled": null, "tag": "OLD"}}));
    assert_eq!(names.server_tag("2"), None);

    // A server without a badge, or one with no text, shows as it can.
    names.learn_user(&json!({"id": "2", "primary_guild": {
        "identity_guild_id": "10", "identity_enabled": true, "tag": "AB", "badge": null}}));
    assert_eq!(names.server_tag("2").unwrap().badge, None);
    names.learn_user(&json!({"id": "2", "primary_guild": {
        "identity_guild_id": "10", "identity_enabled": true, "tag": " "}}));
    assert_eq!(names.server_tag("2"), None);
}

#[test]
pub(super) fn learns_roles_for_name_colours() {
    let mut names = Names::default();
    names.learn_member("10", &json!({"user_id": "2", "roles": ["30", "31"]}));
    let server = Server {
        id: "10".into(),
        role_colors: HashMap::from([("30".into(), (1, 0x3498db)), ("31".into(), (2, 0xe91e63))])
            .into(),
        ..Default::default()
    };
    assert_eq!(
        server.color(names.roles("10", "2")),
        Some(0xe91e63),
        "the highest role's"
    );
    names.learn_member("10", &json!({"user_id": "2", "nick": "Annie"}));
    assert_eq!(
        names.roles("10", "2"),
        ["30", "31"],
        "kept when a member object leaves them out"
    );
    assert!(names.roles("11", "2").is_empty());
}
