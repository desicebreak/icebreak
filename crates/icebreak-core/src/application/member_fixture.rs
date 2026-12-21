//! A Discord server to check a member's menu in, for this crate's tests and
//! other crates' through the `test-fixtures` feature.

use std::{cell::RefCell, sync::RwLock};

use icebreak_discord_api::service::{SharedNames, Snapshot, Status};
use icebreak_discord_proto::{
    marked::{MarkedServer, ServerMarks},
    message::Names,
    ready::{self, permission},
};
use serde_json::json;

use crate::application::new_application;
use icebreak_app_state::prelude::*;

thread_local! {
    /// The views made so far on this test's thread, as the Discord
    /// session keeps them: each test runs on a thread of its own.
    static VIEWS: RefCell<icebreak_discord_text::discord::Views> = RefCell::default();
    /// The snapshots those views were made of, which a test reads back.
    static MADE: RefCell<Vec<Arc<Snapshot>>> = RefCell::default();
}

/// The view the Discord session makes of `snapshot`, sharing what didn't
/// change with the views of the snapshots before it on this thread, as
/// the event that brings it.
pub fn discord_view(snapshot: Snapshot) -> Event {
    let snapshot = Arc::new(snapshot);
    MADE.with_borrow_mut(|made| made.push(snapshot.clone()));
    let view = VIEWS.with_borrow_mut(|views| views.build(snapshot));
    Event::Account(AccountEvent::View(view))
}

/// The snapshot the Discord account's view in `app` was made of on this
/// thread: the view's directory is the snapshot itself.
pub fn discord_snapshot(app: &Application) -> Option<Arc<Snapshot>> {
    let view = app.state.view(Network::Discord)?;
    let directory = Arc::as_ptr(&view.directory).cast::<()>();
    MADE.with_borrow(|made| {
        made.iter()
            .find(|snapshot| Arc::as_ptr(snapshot).cast::<()>() == directory)
            .cloned()
    })
}

/// The view of the last snapshot again, listed by the preference to show
/// the channels hidden from the account, when that changes it.
pub fn discord_hidden(show: bool) -> Option<Event> {
    VIEWS
        .with_borrow_mut(|views| views.show_hidden(show))
        .map(|view| Event::Account(AccountEvent::View(view)))
}

/// Alice, "1", is Staff in a server Owen, "99", owns. Her roles let her
/// kick, ban, time out, rename and manage roles below Staff. Cara, a Lead,
/// is above her; Dave, her friend, has no role; Gus holds Wardens, a low
/// role with Administrator; Hal is timed out. Everyone may change their own
/// nickname, and Alice has #general open, "discord:10:11", in the server
/// "discord:10". "8" is a bot. `alice` names her roles: "30" for Staff,
/// who may also mute, deafen and move members in voice. Dave, server
/// muted, and Alice, on another client, are in the voice channel Lounge,
/// "discord:10:12"; Den, "13", is another, and Vault, "14", is closed to
/// everyone but Leads.
pub fn member_server(alice: &[&str]) -> Application {
    let bits = |bits: u64| bits.to_string();
    let staff = permission::KICK_MEMBERS
        | permission::BAN_MEMBERS
        | permission::MODERATE_MEMBERS
        | permission::MANAGE_ROLES
        | permission::MANAGE_NICKNAMES
        | permission::MUTE_MEMBERS
        | permission::DEAFEN_MEMBERS
        | permission::MOVE_MEMBERS;
    let server = ready::server(&json!({
        "id": "10", "owner_id": "99",
        "properties": {"name": "Test"},
        "roles": [
            {"id": "10", "name": "@everyone", "position": 0, "permissions": bits(
                permission::VIEW_CHANNEL | permission::SEND_MESSAGES | permission::CHANGE_NICKNAME
                | permission::CONNECT)},
            {"id": "60", "name": "Wardens", "position": 1, "permissions": bits(permission::ADMINISTRATOR)},
            {"id": "25", "name": "Bot", "position": 2, "permissions": "0", "managed": true},
            {"id": "20", "name": "Crew", "position": 3, "permissions": "0", "color": 0x3498db},
            {"id": "30", "name": "Staff", "position": 4, "permissions": bits(staff)},
            {"id": "40", "name": "Leads", "position": 5, "permissions": "0"},
        ],
        "channels": [
            {"id": "11", "type": 0, "name": "general", "position": 0},
            {"id": "12", "type": 2, "name": "Lounge", "position": 1},
            {"id": "13", "type": 2, "name": "Den", "position": 2},
            {"id": "14", "type": 2, "name": "Vault", "position": 3, "permission_overwrites": [
                {"id": "10", "type": 0, "allow": "0", "deny": bits(permission::CONNECT)},
                {"id": "40", "type": 0, "allow": bits(permission::CONNECT), "deny": "0"},
            ]},
        ],
    }))
    .unwrap();
    let marks = ServerMarks {
        roles: alice.iter().map(|role| (*role).to_owned()).collect(),
        ..Default::default()
    };
    let mut names = Names::default();
    let soon = chrono::Utc::now() + chrono::Duration::hours(1);
    for (user, name, roles, nick, until) in [
        ("1", "Alice", alice.to_vec(), Some("Al"), None),
        ("3", "Cara", vec!["40"], None, None),
        ("4", "Dave", vec!["20"], None, None),
        ("6", "Gus", vec!["60"], None, None),
        ("7", "Hal", vec![], None, Some(soon.to_rfc3339())),
        ("99", "Owen", vec![], None, None),
    ] {
        names.learn_member(
            "10",
            &json!({
                "user": {"id": user, "username": name.to_lowercase(), "global_name": name},
                "roles": roles, "nick": nick, "communication_disabled_until": until,
            }),
        );
    }
    names.learn_user(&json!({"id": "8", "username": "helper", "bot": true}));
    let mut app = new_application();
    app.apply(discord_view(Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        servers: vec![MarkedServer {
            server: Arc::new(server),
            marks: Arc::new(marks),
        }],
        friends: vec!["4".into()].into(),
        friend_list: vec![icebreak_discord_api::service::Friend {
            decoration: None,
            user_id: "4".into(),
            name: "Dave".into(),
            avatar: String::new(),
            nickname: None,
            since: None,
            presence: None,
            activity: None,
            activities: Default::default(),
            style: None,
        }]
        .into(),
        names: SharedNames::new(Arc::new(RwLock::new(names))),
        voice: [(
            "12".to_owned(),
            vec![
                icebreak_discord_api::service::VoiceMember {
                    joined: None,
                    user_id: "4".into(),
                    name: "Dave".into(),
                    avatar: String::new(),
                    muted: true,
                    deafened: false,
                    server_muted: true,
                    speaking_blocked: false,
                    server_deafened: false,
                    streaming: false,
                    video: false,
                    elsewhere: false,
                    style: None,
                    tag: None,
                },
                icebreak_discord_api::service::VoiceMember {
                    joined: None,
                    user_id: "1".into(),
                    name: "Alice".into(),
                    avatar: String::new(),
                    muted: false,
                    deafened: false,
                    server_muted: false,
                    speaking_blocked: false,
                    server_deafened: false,
                    streaming: false,
                    video: false,
                    elsewhere: true,
                    style: None,
                    tag: None,
                },
            ],
        )]
        .into(),
        ..Default::default()
    }));
    app.dispatch(Action::Overlay(OverlayAction::Navigate(
        Navigation::Server("discord:10".into()),
    )));
    app.dispatch(Action::SelectRoom("discord:10:11".into()));
    let listed = |id: &str, name: &str| ChatMember {
        bot: false,
        id: id.into(),
        name: name.into(),
        username: None,
        role: Role::Member,
        avatar: None,
        decoration: None,
        nameplate: None,
        style: None,
        group: None,
        presence: None,
        color: None,
        activity: None,
        activities: Default::default(),
        roles: Default::default(),
        timed_out_until: None,
        tag: None,
        group_icon: None,
        role_icon: None,
        boosting_since: None,
        color_end: None,
    };
    app.apply(Event::People(PeopleEvent::Members {
        room: "discord:10:11".into(),
        members: Ok(["Al:1", "Cara:3", "Dave:4", "Gus:6", "Hal:7", "Owen:99"]
            .iter()
            .map(|entry| {
                let (name, id) = entry.split_once(':').unwrap();
                listed(id, name)
            })
            .collect()),
    }));
    app
}

/// `app` with Alice free to invite to "Test" and in two more servers:
/// "Club", where she may invite but not to #staff, and whose #news comes
/// first by position though its category lists it after #lobby; and "Den",
/// where only #den's overwrite lets her invite.
pub fn with_clubs(app: &mut Application) {
    let bits = |bits: u64| bits.to_string();
    let invite = bits(permission::VIEW_CHANNEL | permission::CREATE_INSTANT_INVITE);
    let club = ready::server(&json!({
        "id": "50", "owner_id": "99", "properties": {"name": "Club"},
        "roles": [{"id": "50", "name": "@everyone", "position": 0, "permissions": invite}],
        "channels": [
            {"id": "51", "type": 0, "name": "staff", "position": 0, "permission_overwrites": [
                {"id": "50", "type": 0, "allow": "0", "deny": bits(permission::CREATE_INSTANT_INVITE)}]},
            {"id": "52", "type": 0, "name": "lobby", "position": 2},
            {"id": "53", "type": 4, "name": "Info", "position": 0},
            {"id": "54", "type": 0, "name": "news", "position": 1, "parent_id": "53"},
        ],
    }))
    .unwrap();
    let den = ready::server(&json!({
        "id": "60", "owner_id": "99", "properties": {"name": "Den"},
        "roles": [{"id": "60", "name": "@everyone", "position": 0,
                   "permissions": bits(permission::VIEW_CHANNEL)}],
        "channels": [{"id": "61", "type": 0, "name": "den", "position": 0, "permission_overwrites": [
            {"id": "60", "type": 0, "allow": bits(permission::CREATE_INSTANT_INVITE), "deny": "0"}]}],
    }))
    .unwrap();
    let mut snapshot = Snapshot::clone(&crate::application::discord_snapshot(&app).unwrap());
    let mut test = ready::Server::clone(&snapshot.servers[0]);
    test.put_role(&json!({"id": "10", "name": "@everyone", "position": 0,
        "permissions": bits(permission::VIEW_CHANNEL | permission::SEND_MESSAGES
            | permission::CHANGE_NICKNAME | permission::CREATE_INSTANT_INVITE)}));
    snapshot.servers = vec![
        MarkedServer {
            server: Arc::new(test),
            marks: snapshot.servers[0].marks.clone(),
        },
        club.into(),
        den.into(),
    ];
    app.apply(discord_view(snapshot));
}
