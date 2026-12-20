use super::*;
use serde_json::json;

const GUILD: &str = "100";
const MEMBER: u64 = permission::VIEW_CHANNEL | USE_APPLICATION_COMMANDS | permission::SEND_MESSAGES;

fn index() -> CommandIndex {
    CommandIndex::parse(
        &json!({
            "applications": [
                {"id": "7", "name": "Status Bot", "icon": null, "bot_id": "7", "flags": "0",
                 "permissions": {"channels": {"77": false}}},
            ],
            "application_commands": [
                {"id": "1", "type": 1, "application_id": "7", "name": "ping", "description": "Pong",
                 "default_member_permissions": null, "version": "1", "name_default": "ping"},
                {"id": "2", "type": 1, "application_id": "7", "name": "admin", "description": "Admins",
                 "default_member_permissions": "8", "version": "1"},
                {"id": "3", "type": 1, "application_id": "7", "name": "config", "description": "Settings",
                 "default_member_permissions": null, "version": "1", "options": [
                    {"type": 1, "name": "get", "description": "Show it"},
                    {"type": 2, "name": "role", "description": "Roles", "options": [
                        {"type": 1, "name": "set", "description": "Set it", "options": [
                            {"type": 8, "name": "role", "description": "Which", "required": true}]}]}]},
                {"id": "4", "type": 1, "application_id": "7", "name": "spicy", "description": "18+",
                 "nsfw": true, "default_member_permissions": null, "version": "1"},
                {"id": "5", "type": 1, "application_id": "7", "name": "quiet", "description": "Mods",
                 "default_member_permissions": null, "version": "1",
                 "permissions": {"roles": {"20": true, "100": false}}},
                {"id": "6", "type": 3, "application_id": "7", "name": "Quote", "description": "",
                 "default_member_permissions": null, "version": "1", "contexts": [1, 2]},
                {"id": "11", "type": 1, "application_id": "7", "name": "owners", "description": "",
                 "default_member_permissions": "0", "version": "1"},
                {"name": "broken"},
            ],
            "version": "9"
        }),
        false,
    )
}

fn names<'a>(index: &'a CommandIndex, place: &'a Place<'a>) -> Vec<&'a str> {
    index
        .usable(place)
        .map(|command| command.name.as_str())
        .collect()
}

fn channel(permissions: u64, roles: &[String]) -> Place<'_> {
    Place {
        guild: Some(GUILD),
        channel: "50",
        parent: None,
        recipient: None,
        permissions,
        roles,
        nsfw: false,
    }
}

fn dm(recipient: Option<&str>) -> Place<'_> {
    Place {
        guild: None,
        channel: "60",
        parent: None,
        recipient,
        permissions: 0,
        roles: &[],
        nsfw: false,
    }
}

#[test]
fn a_command_goes_back_to_discord_as_the_index_gave_it() {
    let index = index();
    assert_eq!(index.commands.len(), 7, "the unreadable one is left out");
    assert_eq!(index.version, "9");
    let ping = index.command("1").unwrap();
    assert_eq!(
        ping.to_json(),
        json!({"id": "1", "type": 1, "application_id": "7", "name": "ping", "description": "Pong",
               "default_member_permissions": null, "version": "1", "name_default": "ping"})
    );
    let config = index.command("3").unwrap();
    assert_eq!(
        config.to_json()["options"][1]["options"][0]["options"][0]["required"],
        true
    );
    let variants: Vec<_> = config.variants().iter().map(Variant::name).collect();
    assert_eq!(variants, ["config get", "config role set"]);
    assert_eq!(config.variants()[1].path, ["role", "set"]);
    assert_eq!(config.variants()[1].options[0].kind, option::ROLE);
}

#[test]
fn a_servers_commands_follow_its_permissions() {
    let index = index();
    let none: Vec<String> = vec![];
    assert_eq!(names(&index, &channel(MEMBER, &none)), ["ping", "config"]);
    let mods = vec!["20".to_owned()];
    assert_eq!(
        names(&index, &channel(MEMBER, &mods)),
        ["ping", "config", "quiet"]
    );
    assert_eq!(
        names(&index, &channel(permission::ALL, &none)),
        ["ping", "admin", "config", "quiet", "owners"],
        "an administrator may use all but the age-restricted, \"0\" included"
    );
    assert_eq!(
        names(&index, &channel(MEMBER | permission::ADMINISTRATOR, &none)),
        ["ping", "admin", "config", "quiet", "owners"]
    );
    assert!(
        names(&index, &channel(MEMBER & !USE_APPLICATION_COMMANDS, &mods)).is_empty(),
        "commands need Use Application Commands"
    );
    assert!(
        names(&index, &channel(MEMBER & !permission::SEND_MESSAGES, &mods)).is_empty(),
        "and to send there"
    );
    let in_thread = |permissions| Place {
        channel: "98",
        parent: Some("50"),
        ..channel(permissions, &none)
    };
    assert!(names(&index, &in_thread(MEMBER)).is_empty());
    assert_eq!(
        names(
            &index,
            &in_thread(MEMBER | permission::SEND_MESSAGES_IN_THREADS)
        ),
        ["ping", "config"],
        "a thread needs sending in threads"
    );
    let mut off = channel(MEMBER, &none);
    off.channel = "77";
    assert!(names(&index, &off).is_empty(), "the app is off in #77");
    let thread = Place {
        channel: "98",
        parent: Some("77"),
        ..off
    };
    assert!(names(&index, &thread).is_empty(), "and in its threads");
    let everywhere = Permissions {
        channels: HashMap::from([("99".to_owned(), false), ("50".to_owned(), true)]),
        ..Permissions::default()
    };
    assert_eq!(
        channel_rule(&everywhere, GUILD, &thread),
        Some(false),
        "the server's id less one is all channels"
    );
    let general = channel(MEMBER, &none);
    assert_eq!(channel_rule(&everywhere, GUILD, &general), Some(true));
    let adult = Place {
        nsfw: true,
        ..channel(MEMBER, &none)
    };
    assert_eq!(names(&index, &adult), ["ping", "config", "spicy"]);
}

#[test]
fn an_apps_overrides_refuse_but_only_a_commands_allow_past_its_permissions() {
    let index = CommandIndex::parse(
        &json!({
            "applications": [{"id": "7", "name": "Status Bot", "bot_id": "7",
                              "permissions": {"roles": {"20": true, "21": false}}}],
            "application_commands": [
                {"id": "1", "application_id": "7", "name": "ban", "default_member_permissions": "8", "version": "1"},
                {"id": "2", "application_id": "7", "name": "kick", "default_member_permissions": "8", "version": "1",
                 "permissions": {"roles": {"20": true}}},
                {"id": "3", "application_id": "7", "name": "ping", "version": "1"},
            ],
        }),
        false,
    );
    let allowed = vec!["20".to_owned()];
    assert_eq!(
        names(&index, &channel(MEMBER, &allowed)),
        ["kick", "ping"],
        "the app's allow leaves /ban to its default permissions"
    );
    let denied = vec!["21".to_owned()];
    assert!(names(&index, &channel(MEMBER, &denied)).is_empty());
}

#[test]
fn contexts_say_where_a_command_goes() {
    let index = CommandIndex::parse(
        &json!({
            "applications": [{"id": "7", "name": "Status Bot", "bot_id": "7"},
                             {"id": "8", "name": "Notes", "bot_id": "8"}],
            "application_commands": [
                {"id": "1", "application_id": "7", "name": "old", "version": "1"},
                {"id": "2", "application_id": "7", "name": "nodm", "dm_permission": false, "version": "1"},
                {"id": "3", "application_id": "8", "name": "botdm", "contexts": [1], "version": "1"},
                {"id": "4", "application_id": "8", "name": "anywhere", "contexts": [0, 2], "version": "1"},
                {"id": "5", "application_id": "7", "type": 3, "name": "Quote", "contexts": [1, 2], "version": "1"},
            ],
        }),
        false,
    );
    assert_eq!(
        names(&index, &dm(Some("7"))),
        ["old", "anywhere", "Quote"],
        "a DM with Status Bot is only its app's bot DM"
    );
    assert_eq!(
        names(&index, &dm(Some("8"))),
        ["botdm", "Quote"],
        "and a DM with Notes' bot is its bot DM"
    );
    assert_eq!(
        names(&index, &dm(None)),
        ["anywhere", "Quote"],
        "a group DM takes no command without contexts"
    );
    let none: Vec<String> = vec![];
    assert_eq!(
        names(&index, &channel(MEMBER, &none)),
        ["old", "nodm", "anywhere"]
    );
}

#[test]
fn the_accounts_own_apps_are_its_own_where_installed_for_it() {
    let server = index();
    let own = CommandIndex::parse(
        &json!({"applications": [{"id": "7", "name": "Status Bot", "bot_id": "7"},
                                 {"id": "8", "name": "Notes", "flags": "0"}],
                "application_commands": [
                    {"id": "1", "type": 1, "application_id": "7", "name": "ping", "description": "Pong",
                     "integration_types": [0, 1], "version": "1"},
                    {"id": "9", "type": 1, "application_id": "8", "name": "note", "description": "",
                     "default_member_permissions": "8", "integration_types": [1], "contexts": [0, 1, 2],
                     "version": "1"},
                    {"id": "10", "type": 1, "application_id": "8", "name": "unsure", "description": "",
                     "default_member_permissions": "8", "version": "1"}]}),
        true,
    );
    assert!(own.installed_here.is_empty());
    let merged = own.merged(&server).merged(&server);
    assert_eq!(merged.commands.len(), 9);
    assert_eq!(merged.applications.len(), 2);
    assert!(
        merged.app("7").unwrap().permissions.is_some(),
        "the app as the server has it"
    );
    assert!(
        merged.command("1").unwrap().user_installed,
        "the account's copy"
    );
    let none: Vec<String> = vec![];
    let mut off = channel(MEMBER, &none);
    off.channel = "77";
    assert_eq!(
        names(&merged, &off),
        ["ping", "note"],
        "the server's permissions don't hold back what's installed for the account"
    );
    assert_eq!(
        names(
            &merged,
            &channel(MEMBER & !permission::SEND_MESSAGES, &none)
        ),
        ["ping", "note"]
    );
    assert!(
        !names(&merged, &channel(MEMBER, &none)).contains(&"unsure"),
        "without USER_INSTALL the server's rules hold"
    );
}

#[test]
fn age_restricted_commands_go_only_where_offered() {
    let index = index();
    let none: Vec<String> = vec![];
    assert!(!names(&index, &channel(permission::ALL, &none)).contains(&"spicy"));
    let mut adult = dm(Some("7"));
    adult.nsfw = true;
    assert!(names(&index, &adult).contains(&"spicy"));
}

fn owner(name: &str) -> Owner {
    Owner::Guild(name.into())
}

fn served(version: &str) -> Value {
    json!({"applications": [{"id": "7", "name": "Status Bot", "bot_id": "7"}],
           "application_commands": [], "version": version})
}

#[tokio::test]
async fn an_index_is_kept_until_discords_client_would_fetch_it_again() {
    let kept = Kept::default();
    let asked = std::cell::Cell::new(0);
    let mut fetch = |_: String| {
        asked.set(asked.get() + 1);
        async { Ok(Some(served("1"))) }
    };
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    kept.get(Owner::Channel("5".into()), Some("7"), &mut fetch)
        .await
        .unwrap();
    assert_eq!(asked.get(), 2);
    kept.mark(&Stale::Guild {
        guild: "1".into(),
        version: Some("1".into()),
    });
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    assert_eq!(asked.get(), 2, "the version it has");
    kept.mark(&Stale::Guild {
        guild: "1".into(),
        version: Some("2".into()),
    });
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    kept.get(Owner::Channel("5".into()), Some("7"), &mut fetch)
        .await
        .unwrap();
    assert_eq!(asked.get(), 4, "a newer one, and the DM with its bot");
    kept.mark(&Stale::User);
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    assert_eq!(asked.get(), 4);
    kept.mark(&Stale::All);
    kept.get(owner("1"), None, &mut fetch).await.unwrap();
    assert_eq!(asked.get(), 5);
}

#[tokio::test]
async fn a_failed_index_waits_before_asking_again_and_the_oldest_goes_first() {
    let kept = Kept::default();
    let asked = std::cell::Cell::new(0);
    let mut failing = |_: String| {
        asked.set(asked.get() + 1);
        async { Err(anyhow!("refused")) }
    };
    assert!(kept.get(owner("1"), None, &mut failing).await.is_err());
    assert!(kept.get(owner("1"), None, &mut failing).await.is_err());
    assert_eq!(asked.get(), 1, "not again within {RETRY_AFTER:?}");
    let mut fetch = |_: String| async { Ok(Some(served("1"))) };
    let kept = Kept::default();
    for guild in 0..KEPT {
        kept.get(owner(&format!("g{guild}")), None, &mut fetch)
            .await
            .unwrap();
    }
    // The first used again, then one more: the second goes.
    kept.get(owner("g0"), None, &mut fetch).await.unwrap();
    kept.get(owner("new"), None, &mut fetch).await.unwrap();
    let slots = kept.slots();
    assert_eq!(slots.len(), KEPT);
    assert!(slots.iter().any(|slot| slot.owner == owner("g0")));
    assert!(!slots.iter().any(|slot| slot.owner == owner("g1")));
}
