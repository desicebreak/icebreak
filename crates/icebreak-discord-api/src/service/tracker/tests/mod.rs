use serde_json::json;

use super::*;

mod a_forum_posts_first;
mod keeps_servers_through_an;
mod lists_dms_newest_first;
mod orders_servers_as_the;

/// Base64 settings holding only a server order: each folder's servers, a
/// server outside a folder as a folder of one.
fn write_server_order(folders: &[&[u64]]) -> String {
    let entries: Vec<_> = folders
        .iter()
        .map(|servers| settings::Folder {
            servers: servers.iter().map(u64::to_string).collect(),
            ..settings::Folder::default()
        })
        .collect();
    settings::write_server_list(&entries).unwrap()
}

/// The voice server says who is in the call where the gateway's voice
/// states miss them; the gateway's state, once it comes, stands.
#[test]
fn lists_those_the_voice_server_says_are_in_the_call() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [{"id": "2", "username": "ann", "global_name": "Ann", "avatar": "abc"}],
        "guilds": [{"id": "10", "properties": {"name": "Test"}, "channels": [
            {"id": "11", "name": "Lounge", "type": 2, "position": 0},
        ]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "1", "channel_id": "11"}),
    );
    let heard = |users: &[&str]| {
        Some(Heard {
            guild: "10".into(),
            channel: "11".into(),
            users: users.iter().map(|user| (*user).to_owned()).collect(),
        })
    };
    assert!(tracker.hear(heard(&["1", "2", "3"])));
    assert!(!tracker.hear(heard(&["1", "2", "3"])), "nothing changed");
    let in_lounge = |tracker: &mut Tracker| {
        tracker.snapshot().voice["11"]
            .iter()
            .map(|member| (member.user_id.clone(), member.name.clone(), member.muted))
            .collect::<Vec<_>>()
    };
    // Ann by the name Icebreak knows; someone unknown as Discord user.
    assert_eq!(
        in_lounge(&mut tracker),
        [
            ("2".into(), "Ann".into(), false),
            ("3".into(), "Discord user".into(), false),
            ("1".into(), "me".into(), false),
        ]
    );
    // The gateway reports Ann muted: hers is the state shown, once.
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "2", "channel_id": "11", "self_mute": true}),
    );
    let lounge = in_lounge(&mut tracker);
    assert_eq!(lounge.len(), 3);
    assert!(lounge.contains(&("2".into(), "Ann".into(), true)));
    // The voice server says someone left (op 13), and then the call ends.
    tracker.hear(heard(&["1", "2"]));
    assert!(!in_lounge(&mut tracker).iter().any(|(user, ..)| user == "3"));
    tracker.hear(None);
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "1", "channel_id": null}),
    );
    assert_eq!(in_lounge(&mut tracker), [("2".into(), "Ann".into(), true)]);
}

/// A voice state that comes as someone joins says when they did; one
/// listing those already there doesn't, and a change in place keeps it.
#[test]
fn knows_when_someone_joined_voice_only_as_it_happens() {
    let mut tracker = Tracker::from_ready("1".into(), &json!({}), Default::default());
    let joined = |tracker: &mut Tracker, user: &str| {
        tracker
            .snapshot()
            .voice
            .values()
            .flatten()
            .find(|member| member.user_id == user)
            .map(|member| member.joined)
    };
    tracker.apply(
        &Event::PassiveUpdateV1,
        &json!({"guild_id": "10", "voice_states": [{"user_id": "2", "channel_id": "11"}]}),
    );
    assert_eq!(joined(&mut tracker, "2"), Some(None));
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "3", "channel_id": "11"}),
    );
    let at = joined(&mut tracker, "3")
        .flatten()
        .expect("when they joined");
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "3", "channel_id": "11", "self_mute": true}),
    );
    assert_eq!(joined(&mut tracker, "3"), Some(Some(at)), "muting keeps it");
}

/// PASSIVE_UPDATE_V1 lists everyone in voice in a server; V2 says who
/// changed and who left.
#[test]
fn follows_passive_updates() {
    let mut tracker = Tracker::from_ready("1".into(), &json!({}), Default::default());
    let users = |tracker: &mut Tracker| {
        let mut users: Vec<_> = tracker
            .snapshot()
            .voice
            .values()
            .flatten()
            .map(|member| member.user_id.clone())
            .collect();
        users.sort();
        users
    };
    tracker.apply(
        &Event::PassiveUpdateV1,
        &json!({"guild_id": "10", "voice_states": [
            {"user_id": "2", "channel_id": "11"}, {"user_id": "3", "channel_id": "11"},
        ]}),
    );
    assert_eq!(users(&mut tracker), ["2", "3"]);
    tracker.apply(
        &Event::PassiveUpdateV1,
        &json!({"guild_id": "10", "voice_states": [{"user_id": "3", "channel_id": "11"}]}),
    );
    assert_eq!(users(&mut tracker), ["3"]);
    tracker.apply(
        &Event::PassiveUpdateV2,
        &json!({"guild_id": "10", "updated_voice_states": [{"user_id": "4", "channel_id": "11"}],
            "removed_voice_states": ["3"]}),
    );
    assert_eq!(users(&mut tracker), ["4"]);
}

/// Voice states carry no name style or tag: people in voice take
/// theirs from what the member list learned, a server's own style
/// over the account's, as their member rows do.
#[test]
fn voice_members_wear_their_tag_and_name_style() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [{"id": "10", "properties": {"name": "Test"}, "channels": [
            {"id": "11", "name": "Lounge", "type": 2, "position": 0},
        ]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    tracker.apply(
        &Event::ReadySupplemental,
        &json!({
            "guilds": [{"id": "10", "voice_states": [
                {"user_id": "2", "channel_id": "11"},
                {"user_id": "3", "channel_id": "11"},
            ]}],
            "merged_members": [[
                {"user_id": "2", "user": {
                    "id": "2", "username": "ann", "global_name": "Ann",
                    "primary_guild": {"identity_guild_id": "99", "identity_enabled": true, "tag": "GUYS"},
                    "display_name_styles": {"font_id": 3, "effect_id": 2, "colors": [255]},
                }},
                {"user_id": "3", "user": {
                    "id": "3", "username": "bob", "global_name": "Bob",
                    "display_name_styles": {"font_id": 4, "effect_id": 1, "colors": [255]},
                }, "display_name_styles": {"font_id": 8, "effect_id": 3, "colors": [65280]}},
            ]],
        }),
    );
    let snapshot = tracker.snapshot();
    let (ann, bob) = (&snapshot.voice["11"][0], &snapshot.voice["11"][1]);
    assert_eq!(ann.tag.as_ref().map(|tag| &*tag.text), Some("GUYS"));
    let style = ann.style.as_ref().expect("a name style");
    assert_eq!((style.font, style.effect), (3, 2));
    assert_eq!(bob.tag, None);
    let style = bob.style.as_ref().expect("the server's style");
    assert_eq!((style.font, style.effect), (8, 3), "the server's own wins");
}

#[test]
fn tracks_voice_channels_and_names() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [{"id": "2", "username": "ann", "global_name": "Ann", "avatar": "abc"}],
        "guilds": [{"id": "10", "properties": {"name": "Test"}, "channels": [
            {"id": "11", "name": "Lounge", "type": 2, "position": 0},
        ]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    tracker.apply(
        &Event::ReadySupplemental,
        &json!({
            "guilds": [{"id": "10", "voice_states": [
                {"user_id": "2", "channel_id": "11", "self_mute": true},
            ]}],
            "merged_members": [[{"user_id": "2", "nick": "Annie"}]],
        }),
    );
    let snapshot = tracker.snapshot();
    let lounge = &snapshot.voice["11"];
    assert_eq!(lounge.len(), 1);
    assert_eq!(lounge[0].name, "Annie");
    assert!(lounge[0].avatar.ends_with("/avatars/2/abc.png?size=128"));
    assert!(lounge[0].muted);
    assert!(!lounge[0].speaking_blocked);

    for suppress in [true, false] {
        tracker.apply(
            &Event::VoiceStateUpdate,
            &json!({"guild_id": "10", "user_id": "2", "channel_id": "11", "suppress": suppress}),
        );
        let snapshot = tracker.snapshot();
        let ann = &snapshot.voice["11"][0];
        assert_eq!(ann.speaking_blocked, suppress);
        assert!(!ann.muted);
        assert!(!ann.server_muted);
    }

    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "2", "channel_id": null}),
    );
    assert!(tracker.snapshot().voice.is_empty());

    tracker.apply(
        &Event::ChannelCreate,
        &json!({"guild_id": "10", "id": "12", "name": "Games", "type": 2, "position": 1}),
    );
    let names: Vec<_> = tracker.servers[0]
        .voice_channels
        .iter()
        .map(|channel| channel.name.as_str())
        .collect();
    assert_eq!(names, ["Lounge", "Games"]);

    tracker.apply(
        &Event::GuildUpdate,
        &json!({"id": "10", "name": "Renamed", "icon": "ghi"}),
    );
    let server = &tracker.servers[0];
    assert_eq!(server.name, "Renamed");
    assert!(
        server
            .icon
            .as_ref()
            .is_some_and(|icon| icon.contains("/icons/10/ghi.png"))
    );
    assert_eq!(server.voice_channels.len(), 2, "the channels stay");
}

#[test]
fn keeps_when_voice_channels_sessions_started() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test"}, "channels": [
            {"id": "11", "name": "Lounge", "type": 2, "position": 0},
            {"id": "12", "name": "Games", "type": 2, "position": 1},
            {"id": "13", "name": "general", "type": 0, "position": 2},
        ]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    // CHANNEL_INFO lists every channel, with a start time on busy voice
    // channels, written as seconds or as an ISO 8601 time.
    assert!(tracker.apply(
        &Event::ChannelInfo,
        &json!({"guild_id": "10", "channels": [
            {"id": "11", "voice_start_time": 1_767_225_600},
            {"id": "12", "voice_start_time": "2026-01-01T00:10:00+00:00"},
            {"id": "13"},
        ]}),
    ));
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.voice_started.get("11"), Some(&1_767_225_600));
    assert_eq!(snapshot.voice_started.get("12"), Some(&1_767_226_200));
    assert_eq!(snapshot.voice_started.get("13"), None);

    let shared = tracker.snapshot().voice_started;
    assert!(
        Arc::ptr_eq(&shared, &snapshot.voice_started),
        "unchanged, snapshots share the times"
    );
    assert!(
        !tracker.apply(
            &Event::VoiceChannelStartTimeUpdate,
            &json!({"id": "11", "guild_id": "10", "voice_start_time": 1_767_225_600}),
        ),
        "the same time again changes nothing"
    );

    // The last person leaving ends the session; the first joining
    // starts another.
    assert!(tracker.apply(
        &Event::VoiceChannelStartTimeUpdate,
        &json!({"id": "11", "guild_id": "10", "voice_start_time": null}),
    ));
    assert_eq!(tracker.snapshot().voice_started.get("11"), None);
    tracker.apply(
        &Event::VoiceChannelStartTimeUpdate,
        &json!({"id": "11", "guild_id": "10", "voice_start_time": 1_767_230_000}),
    );
    assert_eq!(
        tracker.snapshot().voice_started.get("11"),
        Some(&1_767_230_000)
    );

    // CHANNEL_INFO is whole: a voice channel it gives no time is quiet.
    assert!(tracker.apply(
        &Event::ChannelInfo,
        &json!({"guild_id": "10", "channels": [
            {"id": "12", "voice_start_time": 1_767_226_200},
        ]}),
    ));
    let started = tracker.snapshot().voice_started;
    assert_eq!(started.get("11"), None);
    assert_eq!(started.get("12"), Some(&1_767_226_200));

    // An outage takes the times along with the voice states; the
    // server is asked again once it's back.
    tracker.apply(
        &Event::GuildDelete,
        &json!({"id": "10", "unavailable": true}),
    );
    assert!(tracker.snapshot().voice_started.is_empty());
    tracker.apply(
        &Event::ChannelInfo,
        &json!({"guild_id": "10", "channels": [
            {"id": "12", "voice_start_time": 1_767_226_200},
        ]}),
    );

    // A deleted channel, or a server left, takes its times along.
    tracker.apply(
        &Event::ChannelDelete,
        &json!({"guild_id": "10", "id": "12", "type": 2}),
    );
    assert_eq!(tracker.snapshot().voice_started.get("12"), None);
    tracker.apply(
        &Event::VoiceChannelStartTimeUpdate,
        &json!({"id": "11", "guild_id": "10", "voice_start_time": 1_767_230_000}),
    );
    tracker.apply(&Event::GuildDelete, &json!({"id": "10"}));
    assert!(tracker.snapshot().voice_started.is_empty());
}

#[test]
fn a_server_that_loses_its_boosts_loses_its_role_icons() {
    let ready = json!({
        "user": {"id": "1"},
        "guilds": [{"id": "10", "properties": {"name": "Test", "premium_tier": 2}, "roles": [
            {"id": "20", "name": "Mods", "permissions": "0", "position": 2, "icon": "abc"},
        ]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let mine = ["20".to_owned()];
    assert!(tracker.servers[0].role_icon(&mine).is_some());
    tracker.apply(
        &Event::GuildUpdate,
        &json!({"id": "10", "name": "Test", "premium_tier": 1, "features": []}),
    );
    assert!(tracker.servers[0].role_icon(&mine).is_none());
    assert!(tracker.servers[0].group_role_icon("20").is_none());
    tracker.apply(
        &Event::GuildUpdate,
        &json!({"id": "10", "name": "Test", "premium_tier": 2, "features": ["ROLE_ICONS"]}),
    );
    assert!(tracker.servers[0].role_icon(&mine).is_some());
}
