//! Each snapshot as the account's view: what it says of the account, the
//! lists it shares with the view before, and what changed.

use std::sync::RwLock;

use icebreak_discord_api::service::{BlockedUser, Friend, SharedNames, Status};
use icebreak_discord_proto::{
    marked::ChannelMarks,
    message::Names,
    ready::{Access, Channel, Emoji, Server},
    settings::PrivacySettings,
};
use icebreak_model::chat::AccountPresence;
use icebreak_protocol::chat::Connection;
use serde_json::json;

use super::*;

/// Online, with a friend, someone blocked, and a server whose #secret is
/// hidden from the account; "8" is a bot.
fn snapshot() -> Snapshot {
    let channel = |id: &str| Channel {
        id: id.into(),
        name: id.into(),
        ..Default::default()
    };
    let mut names = Names::default();
    names.learn_user(&json!({"id": "8", "username": "helper", "bot": true}));
    Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        presence: "idle".into(),
        servers: vec![room_lists::marked(
            Server {
                id: "10".into(),
                name: "Test".into(),
                text_channels: vec![channel("11"), channel("12")],
                ..Default::default()
            },
            &[(
                "12",
                ChannelMarks {
                    access: Access::Hidden,
                    ..Default::default()
                },
            )],
        )],
        friends: vec!["4".into()].into(),
        friend_list: vec![Friend {
            tag: Some(icebreak_discord_proto::message::Tag {
                text: "ART".into(),
                badge: None,
                guild: None,
            }),
            user_id: "4".into(),
            name: "Dave".into(),
            avatar: String::new(),
            decoration: None,
            nickname: None,
            since: None,
            presence: None,
            activity: None,
            activities: Default::default(),
            style: None,
        }]
        .into(),
        blocked_list: vec![BlockedUser {
            user_id: "3".into(),
            name: "Cara".into(),
            username: None,
            avatar: String::new(),
        }]
        .into(),
        privacy: Arc::new(PrivacySettings {
            restricted_guilds: vec!["10".into()],
            ..Default::default()
        }),
        names: SharedNames::new(Arc::new(RwLock::new(names))),
        ..Default::default()
    }
}

#[test]
fn a_view_says_what_the_snapshot_does() {
    let mut views = Views::default();
    let view = views.build(Arc::new(snapshot()));
    assert_eq!(view.network, Network::Discord);
    assert_eq!(view.status, Connection::Online);
    assert_eq!(view.user.as_deref(), Some("1"));
    assert_eq!(view.presence, Some(AccountPresence::Idle));
    assert_eq!(view.friend_list[0].name, "Dave");
    assert_eq!(
        view.friend_list[0].tag.as_ref().unwrap().text.as_ref(),
        "ART"
    );
    assert_eq!(view.blocked[0].id, "3");
    assert_eq!(
        view.rooms
            .iter()
            .map(|room| room.id.as_str())
            .collect::<Vec<_>>(),
        ["discord:10:11"],
        "a channel hidden from the account isn't listed"
    );
    assert_eq!(view.servers[0].id, "discord:10");
    let first = view.changes;
    assert!(first.categories && first.emoji && first.stickers && first.privacy);
}

#[test]
fn a_view_shares_what_did_not_change() {
    let mut views = Views::default();
    let earlier = snapshot();
    let before = views.build(Arc::new(earlier.clone()));
    // The tracker shares each list between snapshots while it stays the
    // same, as a clone does.
    let now = views.build(Arc::new(Snapshot {
        presence: "dnd".into(),
        ..earlier.clone()
    }));
    assert_eq!(now.presence, Some(AccountPresence::DoNotDisturb));
    assert!(Arc::ptr_eq(&before.rooms, &now.rooms));
    assert!(Arc::ptr_eq(&before.servers, &now.servers));
    assert!(Arc::ptr_eq(&before.friend_list, &now.friend_list));
    assert!(Arc::ptr_eq(&before.blocked, &now.blocked));
    assert!(Arc::ptr_eq(&before.favorites, &now.favorites));
    let changes = now.changes;
    assert!(!(changes.categories || changes.emoji || changes.stickers || changes.privacy));

    // A server's emoji changing says so, and nothing else about it.
    let mut server = Server::clone(&earlier.servers[0]);
    server.emojis = Arc::new(vec![Emoji {
        id: "70".into(),
        name: "wave".into(),
        available: true,
        ..Default::default()
    }]);
    let mut changed = earlier;
    changed.servers[0].server = Arc::new(server);
    let view = views.build(Arc::new(changed));
    assert!(view.changes.emoji && !view.changes.stickers && !view.changes.categories);
    assert!(Arc::ptr_eq(&before.friend_list, &view.friend_list));
}

#[test]
fn hidden_channels_list_again_on_request() {
    let mut views = Views::default();
    assert!(
        views.show_hidden(true).is_none(),
        "nothing to list again before a snapshot"
    );
    views.show_hidden(false);
    views.build(Arc::new(snapshot()));
    let shown = views.show_hidden(true).expect("the view again");
    assert!(
        shown
            .rooms
            .iter()
            .any(|room| room.id == "discord:10:12" && room.locked)
    );
    assert!(views.show_hidden(true).is_none(), "unchanged, nothing sent");
}

#[test]
fn a_view_answers_from_its_snapshot() {
    let mut views = Views::default();
    let made = Arc::new(snapshot());
    let view = views.build(made.clone());
    let directory = &*view.directory;
    assert!(directory.is_bot("8") && !directory.is_bot("4"));
    let privacy = directory.server_privacy("discord:10").expect("a server's");
    assert!(!privacy.direct_messages && privacy.message_requests);
    assert!(
        std::ptr::addr_eq(Arc::as_ptr(&view.directory), Arc::as_ptr(&made)),
        "the view shares the snapshot"
    );
}
