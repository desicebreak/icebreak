use super::*;

#[test]
pub(super) fn keeps_servers_through_an_outage() {
    let guild = |id: &str, name: &str| {
        json!({"id": id, "properties": {"name": name}, "channels": [
            {"id": format!("{id}1"), "name": "general", "type": 0, "position": 0},
        ]})
    };
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [guild("10", "Test"), guild("20", "Other")],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let listed = |tracker: &mut Tracker| -> Vec<(String, bool, usize)> {
        let mut servers: Vec<_> = tracker
            .snapshot()
            .servers
            .iter()
            .map(|server| {
                let channels = server.text_channels.len();
                (server.name.clone(), server.unavailable, channels)
            })
            .collect();
        servers.sort();
        servers
    };

    tracker.apply(
        &Event::GuildDelete,
        &json!({"id": "10", "unavailable": true}),
    );
    assert_eq!(
        listed(&mut tracker),
        [("Other".into(), false, 1), ("Test".into(), true, 1)],
        "an outage keeps the server as last known"
    );
    // READY in the outage gives only its id; what was shown stays.
    let earlier = tracker.snapshot().servers;
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [{"id": "10", "unavailable": true}, guild("20", "Other")],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    tracker.keep_unavailable(&earlier);
    assert_eq!(
        listed(&mut tracker),
        [("Other".into(), false, 1), ("Test".into(), true, 1)]
    );

    tracker.apply(&Event::GuildCreate, &guild("10", "Test"));
    assert_eq!(
        listed(&mut tracker),
        [("Other".into(), false, 1), ("Test".into(), false, 1)],
        "it's back with its GUILD_CREATE"
    );

    // Without `unavailable`, this account left the server.
    tracker.apply(&Event::GuildDelete, &json!({"id": "10"}));
    assert_eq!(listed(&mut tracker), [("Other".into(), false, 1)]);
}

#[test]
pub(super) fn tracks_onboarding_and_pending_verification_through_member_updates() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [{
            "id": "10",
            "owner_id": "99",
            "properties": {
                "name": "Community",
                "features": ["COMMUNITY", "GUILD_ONBOARDING", "GUILD_ONBOARDING_HAS_PROMPTS", "MEMBER_VERIFICATION_GATE_ENABLED"]
            }
        }],
        "merged_members": [[{
            "user_id": "1",
            "roles": [],
            "pending": true,
            "flags": icebreak_discord_proto::onboarding::STARTED_ONBOARDING
        }]]
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let first = tracker.snapshot();
    assert!(first.servers[0].marks.pending);
    assert!(first.servers[0].marks.onboarding_needed);

    tracker.apply(
        &Event::GuildMemberUpdate,
        &json!({
            "guild_id": "10",
            "user": {"id": "1"},
            "roles": ["20"],
            "pending": false,
            "flags": icebreak_discord_proto::onboarding::COMPLETED_ONBOARDING
        }),
    );
    let updated = tracker.snapshot();
    assert!(!updated.servers[0].marks.pending);
    assert!(!updated.servers[0].marks.onboarding_needed);

    // The server turns onboarding off while this account is in it.
    assert!(updated.servers[0].onboarding);
    tracker.apply(
        &Event::GuildUpdate,
        &json!({"id": "10", "name": "Community", "features": ["COMMUNITY"]}),
    );
    assert!(!tracker.snapshot().servers[0].onboarding);
}

#[test]
pub(super) fn a_member_from_before_onboarding_is_not_sent_to_it() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "guilds": [{
            "id": "10",
            "owner_id": "99",
            "properties": {
                "name": "Community",
                "features": ["COMMUNITY", "GUILD_ONBOARDING", "GUILD_ONBOARDING_HAS_PROMPTS"]
            }
        }],
        "merged_members": [[{"user_id": "1", "roles": [], "flags": 0}]]
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    assert!(!tracker.snapshot().servers[0].marks.onboarding_needed);
}

#[test]
pub(super) fn tells_a_server_mute_from_ones_own() {
    let ready = json!({"user": {"id": "1", "username": "me"}});
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let flags = |tracker: &mut Tracker| {
        let member = tracker.snapshot().voice["11"][0].clone();
        (
            member.muted,
            member.server_muted,
            member.deafened,
            member.server_deafened,
        )
    };
    let state = |extra: Value| {
        let mut state = json!({"guild_id": "10", "user_id": "2", "channel_id": "11"});
        state
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        state
    };
    tracker.apply(&Event::VoiceStateUpdate, &state(json!({"self_mute": true})));
    assert_eq!(flags(&mut tracker), (true, false, false, false));
    tracker.apply(
        &Event::VoiceStateUpdate,
        &state(json!({"mute": true, "deaf": true})),
    );
    assert_eq!(
        flags(&mut tracker),
        (true, true, true, true),
        "the server's"
    );
}

#[test]
pub(super) fn marks_this_account_in_voice_on_another_client() {
    let ready = json!({"session_id": "here", "user": {"id": "1", "username": "me"}});
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    tracker.apply(
        &Event::ReadySupplemental,
        &json!({"guilds": [{"id": "10", "voice_states": [
            {"user_id": "1", "channel_id": "11", "session_id": "phone"},
            {"user_id": "2", "channel_id": "11", "session_id": "theirs"},
        ]}]}),
    );
    let elsewhere = |tracker: &mut Tracker| {
        let snapshot = tracker.snapshot();
        let mut members: Vec<_> = snapshot.voice["11"]
            .iter()
            .map(|member| (member.user_id.clone(), member.elsewhere))
            .collect();
        members.sort();
        members
    };
    assert_eq!(
        elsewhere(&mut tracker),
        [("1".into(), true), ("2".into(), false)],
        "only this account's state is another client's"
    );
    assert!(
        !tracker.in_voice_here("10"),
        "leaving would end the phone's call"
    );
    let update = json!({"guild_id": "10", "token": "t", "endpoint": "e"});
    assert!(tracker.moved(&Event::VoiceServerUpdate, &update).is_none());

    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"guild_id": "10", "user_id": "1", "channel_id": "11", "session_id": "here"}),
    );
    assert_eq!(elsewhere(&mut tracker)[0], ("1".into(), false));
    assert!(tracker.in_voice_here("10"));
}

#[test]
pub(super) fn tracks_dm_calls_and_whom_they_ring() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [{"id": "2", "username": "ann", "global_name": "Ann", "avatar": "abc"}],
        "private_channels": [{"id": "20", "type": 1, "recipient_ids": ["2"]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    tracker.apply(
        &Event::CallCreate,
        &json!({"channel_id": "20", "message_id": "30", "region": "rotterdam",
        "ringing": ["1"], "voice_states": [
            {"user_id": "2", "channel_id": "20", "session_id": "s", "self_mute": true},
        ]}),
    );
    let snapshot = tracker.snapshot();
    let call = &snapshot.voice["20"];
    assert_eq!((call[0].name.as_str(), call[0].muted), ("Ann", true));
    assert!(call[0].avatar.ends_with("/avatars/2/abc.png?size=128"));
    let ringing: Vec<_> = snapshot.conversations[0]
        .ringing
        .iter()
        .map(|person| (person.user_id.as_str(), person.name.as_str()))
        .collect();
    assert_eq!(ringing, [("1", "me")]);
    // Automatic until someone changes the region, as Discord's client shows it.
    assert!(snapshot.conversations[0].call_region.is_none());

    // Answering: this account joins, without a server, and stops ringing.
    tracker.apply(
        &Event::VoiceStateUpdate,
        &json!({"user_id": "1", "channel_id": "20", "session_id": "mine"}),
    );
    tracker.apply(
        &Event::CallUpdate,
        &json!({"channel_id": "20", "message_id": "30", "ringing": []}),
    );
    assert_eq!(tracker.voice_channel(PRIVATE), Some("20"));
    assert_eq!(tracker.voice_session(PRIVATE), Some("mine"));
    let snapshot = tracker.snapshot();
    assert_eq!(snapshot.voice["20"].len(), 2);
    assert!(snapshot.conversations[0].ringing.is_empty());
    assert!(snapshot.conversations[0].call_region.is_none());

    tracker.apply(
        &Event::CallUpdate,
        &json!({"channel_id": "20", "message_id": "30", "region": "us-east", "ringing": []}),
    );
    assert_eq!(
        tracker.snapshot().conversations[0].call_region.as_deref(),
        Some("us-east")
    );

    tracker.apply(&Event::CallDelete, &json!({"channel_id": "20"}));
    let snapshot = tracker.snapshot();
    assert!(snapshot.voice.is_empty());
    assert!(snapshot.conversations[0].call_region.is_none());
}

#[test]
pub(super) fn dms_show_their_persons_presence() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [
            {"id": "2", "username": "ann", "global_name": "Ann"},
            {"id": "3", "username": "cy"},
        ],
        "private_channels": [
            {"id": "20", "type": 1, "recipient_ids": ["2"]},
            {"id": "30", "type": 3, "recipient_ids": ["2", "3"], "name": "Group"},
        ],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    assert_eq!(
        tracker.snapshot().conversations[0].presence,
        None,
        "unknown until Discord says"
    );
    let away = json!({"user": {"id": "2"}, "status": "idle",
        "activities": [{"type": 4, "name": "Custom Status", "state": "making tea"}]});
    assert!(
        tracker.apply(&Event::PresenceUpdate, &away),
        "Ann's DM shows it"
    );
    assert!(
        !tracker.apply(&Event::PresenceUpdate, &away),
        "the same again changes nothing"
    );
    let snapshot = tracker.snapshot();
    let dm = snapshot
        .conversations
        .iter()
        .find(|dm| dm.id == "20")
        .unwrap();
    assert_eq!(dm.presence, Some(Presence::Idle));
    assert_eq!(dm.activity.as_deref(), Some("making tea"));
    let group = snapshot
        .conversations
        .iter()
        .find(|dm| dm.id == "30")
        .unwrap();
    assert_eq!(group.presence, None, "idle does not mark a group online");
    assert!(tracker.apply(
        &Event::PresenceUpdate,
        &json!({"user": {"id": "3"}, "status": "online"})
    ));
    let snapshot = tracker.snapshot();
    let group = snapshot
        .conversations
        .iter()
        .find(|dm| dm.id == "30")
        .unwrap();
    assert_eq!(group.presence, Some(Presence::Online));
    // Someone with no DM or group DM doesn't change the list.
    assert!(!tracker.apply(
        &Event::PresenceUpdate,
        &json!({"user": {"id": "4"}, "status": "online"})
    ));
}

#[test]
pub(super) fn a_dm_shows_the_presence_of_a_shared_server() {
    let ready = json!({
        "user": {"id": "1", "username": "me"},
        "users": [{"id": "2", "username": "ann"}, {"id": "3", "username": "cy"}],
        "private_channels": [{"id": "20", "type": 1, "recipient_ids": ["2"]}],
    });
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    let presence = |tracker: &mut Tracker| tracker.snapshot().conversations[0].presence;
    tracker.apply(
        &Event::ReadySupplemental,
        &json!({"merged_presences": {"friends": [], "guilds": [[
            {"user_id": "2", "status": "idle"},
            {"user_id": "3", "status": "online"},
        ]]}}),
    );
    assert_eq!(presence(&mut tracker), Some(Presence::Idle));
    assert!(
        !tracker.presences.contains_key("3"),
        "nobody keeps the presence of a member with no DM"
    );
    assert!(tracker.apply(
        &Event::PresenceUpdate,
        &json!({"guild_id": "10", "user": {"id": "2"}, "status": "dnd"})
    ));
    assert_eq!(presence(&mut tracker), Some(Presence::DoNotDisturb));
    assert!(
        !tracker.apply(
            &Event::PresenceUpdate,
            &json!({"guild_id": "11", "user": {"id": "2"}, "status": "dnd"})
        ),
        "another server's copy changes nothing"
    );
    assert!(!tracker.apply(
        &Event::PresenceUpdate,
        &json!({"guild_id": "10", "user": {"id": "3"}, "status": "idle"})
    ));
    assert!(!tracker.presences.contains_key("3"));
    let row = |user: &str, status: &str| json!({"member": {"user": {"id": user}, "presence": {"status": status}}});
    assert!(
        tracker.apply(
            &Event::GuildMemberListUpdate,
            &json!({"guild_id": "10", "id": "everyone", "ops": [
                {"op": "SYNC", "range": [0, 99], "items": [{"group": {"id": "online"}}, row("3", "online")]},
                {"op": "UPDATE", "index": 4, "item": row("2", "online")},
            ]}),
        ),
        "a member list's row shows in the DM"
    );
    assert_eq!(presence(&mut tracker), Some(Presence::Online));
    assert!(!tracker.presences.contains_key("3"));
}

#[test]
pub(super) fn favorites_follow_ready_and_partial_updates() {
    let encoded = icebreak_discord_proto::favorites::change("", 42, 0, true, false)
        .unwrap()
        .unwrap();
    let ready = json!({"user": {"id": "1", "username": "me"}, "guilds": [], "user_settings_proto": encoded});
    let mut tracker = Tracker::from_ready("1".into(), &ready, Default::default());
    assert!(tracker.snapshot().favorites.contains(42));
    let before = tracker.snapshot().favorites;
    tracker.favorite_settings(&settings::encode_status(&settings::write_status(
        &[],
        "idle",
        1,
    )));
    assert_eq!(
        tracker.status, "online",
        "a Favorites refresh leaves unrelated settings alone"
    );
    tracker.apply(&Event::UserSettingsProtoUpdate, &json!({"settings": {"type": 1, "proto": settings::encode_status(&settings::write_custom(&[], None, 1))}, "partial": true}));
    assert!(Arc::ptr_eq(&before, &tracker.snapshot().favorites));
    let cleared = icebreak_discord_proto::favorites::change(&encoded, 42, 0, false, false)
        .unwrap()
        .unwrap();
    tracker.apply(
        &Event::UserSettingsProtoUpdate,
        &json!({"settings": {"type": 1, "proto": cleared}, "partial": true}),
    );
    assert!(tracker.snapshot().favorites.entries.is_empty());
}
