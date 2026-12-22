//! Discord's direct messages, groups and friends.

use super::*;

/// Alice's Discord DMs: one with Annie, and a group with Annie and Ben. Her
/// friends are Annie, Ben and Cara.
#[cfg(feature = "discord")]
fn discord_dms(extra: Vec<icebreak_discord_api::service::Conversation>) -> Application {
    use icebreak_discord_api::service::{Conversation, Friend, Snapshot, Status};
    let friend = |id: &str, name: &str| Friend {
        tag: None,
        decoration: None,
        user_id: id.into(),
        name: name.into(),
        avatar: String::new(),
        nickname: None,
        since: None,
        presence: None,
        activity: None,
        activities: Default::default(),
        style: None,
    };
    let mut conversations = vec![
        Conversation {
            id: "30".into(),
            name: "Annie".into(),
            person: Some("2".into()),
            people: 2,
            ..Default::default()
        },
        Conversation {
            id: "31".into(),
            name: "Hikers".into(),
            group: true,
            people: 3,
            ..Default::default()
        },
    ];
    conversations.extend(extra);
    let mut app = new_application();
    app.apply(discord_event(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        friends: vec!["2".into(), "3".into(), "4".into()].into(),
        friend_list: vec![
            friend("2", "Annie"),
            friend("3", "Ben"),
            friend("4", "Cara"),
        ]
        .into(),
        conversations: conversations.into_iter().map(Arc::new).collect(),
        ..Default::default()
    }));
    app
}

mod dm_lists;
#[cfg(feature = "discord")]
mod dm_requests;
#[cfg(feature = "discord")]
mod group_dms;
