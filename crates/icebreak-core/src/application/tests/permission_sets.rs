//! `Application::may` answers from the permission sets Discord's rooms and
//! servers carry (`allowed`), and answers as it did when it worked them out
//! from the snapshot's roles and overwrites: for every server, category,
//! channel and thread listed and every permission. A channel not listed,
//! such as one hidden from this account, answers no. Against the fake
//! Discord, they keep doing so as roles, this account's roles, overwrites
//! and a timeout change, and the composer locks with them (risk R2 of the
//! backend design).

use super::*;
use icebreak_discord_api::service::Snapshot;
use icebreak_discord_text::discord::permissions::bits;
use icebreak_model::chat::{Permission, Permissions};

/// What `may` answered before it asked the sets: the snapshot's roles and
/// overwrites for a channel, a category, or the server.
fn snapshot_may(snapshot: &Snapshot, place: &str, permission: Permission) -> bool {
    let Some((server, id, me)) = snapshot.place(place) else {
        return false;
    };
    let roles = &server.marks.roles;
    let channel = id.and_then(|id| server.server.channel(id));
    let held = match (channel, id) {
        (Some(channel), _) => server.channel_permissions(channel, me, roles),
        (None, Some(id)) => server
            .category_permissions(id, me, roles)
            .unwrap_or_else(|| server.server_permissions(me, roles)),
        (None, None) => server.server_permissions(me, roles),
    };
    held & bits(permission) != 0
}

/// The snapshot a test made the app's Discord view of.
fn made(app: &Application) -> Arc<Snapshot> {
    crate::application::discord_snapshot(app).expect("a Discord snapshot")
}

/// The snapshot the backend's Discord session made the app's view of.
fn served(app: &Application) -> Arc<Snapshot> {
    let view = app.state.view(Network::Discord).expect("a Discord view");
    let directory = Arc::into_raw(view.directory.clone()).cast::<Snapshot>();
    // SAFETY: the session makes each view with `discord::Views::build`,
    // whose directory is the `Arc<Snapshot>` it was made of, unsized to
    // `Arc<dyn Directory>`; `from_raw` takes back the count `into_raw`
    // gave up.
    unsafe { Arc::from_raw(directory) }
}

/// Asks `may`, the sets and `snapshot`, the one the app's view was made
/// of, the same of every place listed from it, and `may` of each channel
/// not listed; returns how many listed places it compared.
fn assert_sets_answer_as_may(app: &Application, snapshot: &Snapshot) -> usize {
    let same = |place: &str, held: Permissions| {
        for permission in Permissions::all() {
            let may = app.may(place, permission);
            assert_eq!(may, held.contains(permission), "{place}: {permission:?}");
            assert_eq!(
                may,
                snapshot_may(snapshot, place, permission),
                "{place}: {permission:?} as the snapshot says"
            );
        }
    };
    let mut compared = 0;
    for server in &snapshot.servers {
        let id = discord::server_id(&server.id);
        let listed = app
            .state
            .servers
            .iter()
            .find(|listed| listed.id == id)
            .expect("each server listed");
        same(&id, listed.allowed);
        assert_eq!(listed.category_allowed.len(), server.categories.len());
        for (category, held) in &listed.category_allowed {
            same(category, *held);
        }
        compared += 1 + listed.category_allowed.len();
        for channel in server.channels() {
            let id = discord::room_id(&server.id, &channel.id);
            match app.state.rooms.iter().find(|room| room.id == id) {
                Some(room) => {
                    same(&id, room.allowed);
                    compared += 1;
                }
                None if server.categories.contains_key(&channel.id) => {}
                None => assert!(
                    Permissions::all().iter().all(|p| !app.may(&id, p)),
                    "{id} isn't listed, so it answers no"
                ),
            }
        }
    }
    // A DM holds nothing, as `may` answers there.
    for room in app.state.rooms.iter().filter(|room| room.direct) {
        same(&room.id, room.allowed);
    }
    compared
}

#[test]
#[cfg(feature = "discord")]
fn the_sets_answer_as_may_does() {
    let mut app = discord_server();
    assert!(assert_sets_answer_as_may(&app, &made(&app)) > 3);
    // Hidden channels listed too.
    app.state.show_hidden_channels = true;
    let snapshot = icebreak_discord_api::service::Snapshot::clone(
        &crate::application::discord_snapshot(&app).unwrap(),
    );
    app.apply(discord_event(snapshot));
    assert_sets_answer_as_may(&app, &made(&app));
    // Mods given to this account.
    change_marks(&mut app, |_, marks| marks.roles.push("20".into()));
    assert_sets_answer_as_may(&app, &made(&app));
}

/// Posts to one of the fake's `/_control` endpoints.
#[cfg(feature = "discord")]
fn control(path: &str, body: &str) {
    use std::io::{Read, Write};
    let server = icebreak_discord_proto::client::test_server().unwrap();
    let address = server.trim_start_matches("http://").trim_end_matches('/');
    let mut stream = std::net::TcpStream::connect(address).unwrap();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.contains("200 OK"), "{path}: {answer}");
}

#[test]
#[cfg(feature = "discord")]
#[ignore = "needs testing/fake_discord.ts and ICEBREAK_DISCORD_TEST_SERVER"]
fn the_sets_follow_roles_overwrites_and_timeouts_on_the_fake() {
    use crate::backend::Backend;
    use icebreak_discord_proto::ready::{Overwrite, permission};
    use icebreak_protocol::{chat::Start, runtime::BackgroundRuntime};
    use std::time::{Duration, Instant};
    assert!(
        icebreak_discord_proto::client::test_server().is_some(),
        "set ICEBREAK_DISCORD_TEST_SERVER to the fake Discord"
    );
    // The fake's "Server", #general, Alice, and her Crew role, below her
    // Staff.
    let (guild, general) = ("1400000000000000100", "1400000000000000102");
    let (alice, crew) = ("1400000000000000001", "1400000000000000112");
    let general_room = discord::room_id(guild, general);
    let server_id = discord::server_id(guild);
    let runtime = Arc::new(BackgroundRuntime::new().unwrap());
    let root = tempfile::tempdir().unwrap();
    let (backend, mut events) = Backend::start(runtime, root.path().into(), Start::Restore);
    let mut app = new_application();
    app.state.show_hidden_channels = true;
    // Applies events, as the window does, until `done` holds.
    let mut until = |app: &mut Application, what: &str, done: &dyn Fn(&Application) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !done(app) {
            let Ok(event) = events.try_recv() else {
                assert!(Instant::now() < deadline, "never: {what}");
                std::thread::sleep(Duration::from_millis(2));
                continue;
            };
            for effect in app.apply(event) {
                if let Effect::Backend(command) = effect {
                    let _ = backend.send(command);
                }
            }
        }
    };
    let room = |app: &Application| {
        app.state
            .rooms
            .iter()
            .find(|room| room.id == general_room)
            .cloned()
    };
    let server = |app: &Application| {
        app.state
            .servers
            .iter()
            .find(|server| server.id == server_id)
            .map(|server| server.allowed)
    };
    until(&mut app, "online with #general", &|app| {
        app.state.discord().online && room(app).is_some()
    });
    let compared = assert_sets_answer_as_may(&app, &served(&app));
    assert!(compared > 3, "only {compared} places compared");
    let open = room(&app).unwrap();
    assert!(!open.read_only && open.allowed.contains(Permission::SendMessages));
    assert!(server(&app).unwrap().contains(Permission::ManageChannels));

    // A second session of Alice's changes "Server" as its settings do.
    let changes = tokio::runtime::Runtime::new().unwrap();
    let discord = changes.block_on(async {
        let discord = icebreak_discord_api::service::Discord::start(
            icebreak_discord_api::token::load().unwrap(),
        )
        .unwrap();
        let mut snapshots = discord.snapshots();
        tokio::time::timeout(
            Duration::from_secs(10),
            snapshots.wait_for(|snapshot| {
                snapshot.status == icebreak_discord_api::service::Status::Online
            }),
        )
        .await
        .expect("the second session comes online")
        .unwrap();
        discord
    });

    // An overwrite keeps Crew from sending in #general: it locks.
    let quiet = Overwrite {
        id: crew.into(),
        member: false,
        allow: 0,
        deny: permission::SEND_MESSAGES,
    };
    changes
        .block_on(discord.put_overwrites(general, &[quiet]))
        .unwrap();
    until(&mut app, "#general locked by its overwrite", &|app| {
        room(app).is_some_and(|room| room.read_only)
    });
    assert!(
        !room(&app)
            .unwrap()
            .allowed
            .contains(Permission::SendMessages)
    );
    assert_sets_answer_as_may(&app, &served(&app));
    changes
        .block_on(discord.delete_overwrite(general, crew))
        .unwrap();
    until(&mut app, "#general open again", &|app| {
        room(app).is_some_and(|room| !room.read_only)
    });
    assert!(
        room(&app)
            .unwrap()
            .allowed
            .contains(Permission::SendMessages)
    );
    assert_sets_answer_as_may(&app, &served(&app));

    // Crew loses its permissions: Alice may no longer manage channels.
    let role = serde_json::json!({"name": "Crew", "permissions": "0", "color": 0,
        "colors": {"primary_color": 0, "secondary_color": null, "tertiary_color": null},
        "hoist": false, "mentionable": false, "unicode_emoji": null});
    changes
        .block_on(discord.save_roles(guild, &[], Some((crew, &role))))
        .unwrap();
    until(&mut app, "Crew's permissions gone", &|app| {
        server(app).is_some_and(|held| !held.contains(Permission::ManageChannels))
    });
    assert_sets_answer_as_may(&app, &served(&app));
    control("/_control/roles-reset", "");
    until(&mut app, "Crew's permissions back", &|app| {
        server(app).is_some_and(|held| held.contains(Permission::ManageChannels))
    });
    assert_sets_answer_as_may(&app, &served(&app));

    // Alice loses Crew itself.
    changes
        .block_on(discord.remove_role_member(guild, crew, alice))
        .unwrap();
    until(&mut app, "Alice without Crew", &|app| {
        server(app).is_some_and(|held| !held.contains(Permission::ManageChannels))
    });
    assert_sets_answer_as_may(&app, &served(&app));
    control("/_control/members-reset", "");
    until(&mut app, "Alice with Crew again", &|app| {
        server(app).is_some_and(|held| held.contains(Permission::ManageChannels))
    });
    assert_sets_answer_as_may(&app, &served(&app));

    // Timed out, she may only read: the composer locks, and opens again
    // when the timeout ends.
    control("/_control/timeout-alice", "60");
    until(&mut app, "#general locked by the timeout", &|app| {
        room(app).is_some_and(|room| {
            room.read_only && room.allowed == Permission::ViewChannel | Permission::ReadHistory
        })
    });
    assert_sets_answer_as_may(&app, &served(&app));
    control("/_control/timeout-alice", "0");
    until(&mut app, "the timeout over", &|app| {
        room(app).is_some_and(|room| !room.read_only)
    });
    assert!(
        room(&app)
            .unwrap()
            .allowed
            .contains(Permission::SendMessages)
    );
    assert_sets_answer_as_may(&app, &served(&app));
}
