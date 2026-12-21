use super::queries::affinities_of;
use super::*;
use serde_json::json;

#[test]
fn sessions_are_read_as_discord_lists_them() {
    let answer = json!({"user_sessions": [
        {"id_hash": "abc", "approx_last_used_time": "2026-11-20T10:00:00Z",
         "client_info": {"os": "Linux", "platform": "Icebreak", "location": "Berlin"}},
        {"client_info": {}}
    ]});
    let sessions = sessions_of(&answer);
    assert_eq!(sessions.len(), 1, "one without an id hash is left out");
    assert_eq!(sessions[0].os.as_deref(), Some("Linux"));
    assert_eq!(sessions[0].location.as_deref(), Some("Berlin"));
}

#[test]
fn affinities_are_read_from_each_of_discords_answers() {
    // docs.discord.food, resources/user: v1's example shape.
    let v1 = affinities_of(&json!({"user_affinities": [
        {"user_id": "2", "affinity": 0.25},
        {"user_id": "3", "affinity": 0.75},
        {"affinity": 1.0}
    ]}));
    assert_eq!(v1.users.len(), 2, "one without an id is left out");
    assert_eq!(v1.users[0].person, "3", "highest first");
    assert!(v1.users[0].dm_rank.is_none());
    assert!(v1.servers.is_empty());

    // v2, from the same page's example.
    let v2 = affinities_of(&json!({"user_affinities": [{
        "other_user_id": "1001086404203389018", "user_segment": "HFU_MAU",
        "other_user_segment": "HFU_MAU", "is_friend": true,
        "dm_probability": 0.8697, "dm_rank": 1, "vc_probability": 0.0048,
        "vc_rank": 4, "server_message_probability": 0.8469,
        "server_message_rank": 6, "communication_probability": 0.5738,
        "communication_rank": 1
    }]}));
    let person = &v2.users[0];
    assert_eq!(person.person, "1001086404203389018");
    assert_eq!(person.affinity, 0.5738);
    assert_eq!(person.is_friend, Some(true));
    assert_eq!(person.vc_rank, Some(4));
    assert_eq!(person.user_segment.as_deref(), Some("HFU_MAU"));

    let servers = affinities_of(&json!({"guild_affinities": [
        {"guild_id": "9", "affinity": 0.5}
    ]}));
    assert_eq!(servers.servers[0].server, crate::discord::server_id("9"));
}
