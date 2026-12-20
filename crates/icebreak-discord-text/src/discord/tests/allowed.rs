//! What a room's, a category's and a server's `allowed` hold, and that the
//! index makes them again when roles, overwrites or a timeout change.

use icebreak_discord_proto::ready::{
    Category, Overwrite, Timeout,
    permission::{
        ATTACH_FILES, MANAGE_CHANNELS, MANAGE_MESSAGES, READ_MESSAGE_HISTORY, SEND_MESSAGES,
        VIEW_CHANNEL,
    },
};

use icebreak_model::chat::Permission;

use super::*;

const ME: &str = "1";
const GUILD: &str = "10";
const MODS: &str = "20";

fn deny(id: &str, bits: u64) -> Overwrite {
    Overwrite {
        id: id.into(),
        member: false,
        allow: 0,
        deny: bits,
    }
}

/// "Server": @everyone may view, send, attach and read; Mods manage
/// messages. #general is open, #news keeps @everyone from sending, the
/// thread under #news takes its overwrites, and the category lets this
/// account manage channels.
fn server() -> Server {
    let channel = |id: &str, overwrites: Vec<Overwrite>| Channel {
        id: id.into(),
        name: id.into(),
        parent: Some("30".into()),
        overwrites: Arc::new(overwrites),
        ..Default::default()
    };
    let category = Category {
        name: "Talk".into(),
        overwrites: Arc::new(vec![Overwrite {
            id: ME.into(),
            member: true,
            allow: MANAGE_CHANNELS,
            deny: 0,
        }]),
        ..Default::default()
    };
    let thread = Channel {
        thread: Some(Box::new(icebreak_discord_proto::ready::Thread {
            joined: true,
            ..Default::default()
        })),
        parent: Some("12".into()),
        ..channel("41", vec![])
    };
    Server {
        id: GUILD.into(),
        text_channels: vec![
            channel("11", vec![]),
            channel("12", vec![deny(GUILD, SEND_MESSAGES)]),
        ],
        threads: Arc::new(vec![thread]),
        categories: Arc::new([("30".to_owned(), category)].into_iter().collect()),
        roles: Arc::new(
            [
                (
                    GUILD.to_owned(),
                    VIEW_CHANNEL | SEND_MESSAGES | ATTACH_FILES | READ_MESSAGE_HISTORY,
                ),
                (MODS.to_owned(), MANAGE_MESSAGES),
            ]
            .into_iter()
            .collect(),
        ),
        ..Default::default()
    }
}

fn snapshot(server: MarkedServer) -> Snapshot {
    Snapshot {
        user_id: Some(ME.into()),
        servers: vec![server],
        ..Default::default()
    }
}

fn marked_with(server: Server, roles: &[&str]) -> MarkedServer {
    let marks = ServerMarks {
        roles: roles.iter().map(|role| (*role).to_owned()).collect(),
        ..Default::default()
    };
    MarkedServer::marked(server, marks, |_| ChannelMarks::default())
}

fn room<'a>(index: &'a Index, channel: &str) -> &'a ChatRoom {
    let id = room_id(GUILD, channel);
    index.rooms().find(|room| room.id == id).unwrap()
}

#[test]
fn rooms_hold_what_roles_and_overwrites_allow() {
    let mut index = Index::default();
    index.update(&snapshot(marked_with(server(), &[])), false);
    let general = room(&index, "11").allowed;
    assert!(general.contains(Permission::SendMessages));
    assert!(general.contains(Permission::AttachFiles));
    assert!(!general.contains(Permission::ManageMessages));
    assert!(
        !room(&index, "12")
            .allowed
            .contains(Permission::SendMessages)
    );
    // A thread takes its channel's overwrites.
    assert!(
        !room(&index, "41")
            .allowed
            .contains(Permission::SendMessages)
    );
    let listed = index.servers().next().unwrap();
    assert_eq!(
        listed.allowed,
        Permission::ViewChannel
            | Permission::SendMessages
            | Permission::AttachFiles
            | Permission::ReadHistory
    );
    assert_eq!(listed.capabilities, Network::Discord.info().servers);
    let [(category, held)] = listed.category_allowed.as_slice() else {
        panic!("one category");
    };
    assert_eq!(&**category, room_id(GUILD, "30"));
    assert!(held.contains(Permission::ManageChannels));
    // Its channels share the category's room id.
    let shared = room(&index, "11").category_id.clone().unwrap();
    assert!(Arc::ptr_eq(&shared, category));
}

#[test]
fn the_owner_and_administrators_hold_everything() {
    let owned = Server {
        owner_id: Some(ME.into()),
        ..server()
    };
    let mut index = Index::default();
    index.update(&snapshot(marked_with(owned, &[])), false);
    assert_eq!(room(&index, "12").allowed, Permissions::all());
    assert_eq!(index.servers().next().unwrap().allowed, Permissions::all());
}

#[test]
fn a_dm_and_an_account_not_yet_known_hold_nothing() {
    let unknown = Snapshot {
        user_id: None,
        ..snapshot(marked_with(server(), &[]))
    };
    let mut index = Index::default();
    index.update(&unknown, false);
    assert!(index.rooms().all(|room| room.allowed.is_empty()));
    let listed = index.servers().next().unwrap();
    assert!(listed.allowed.is_empty());
    assert!(
        listed
            .category_allowed
            .iter()
            .all(|(_, held)| held.is_empty())
    );
    // Once it's known, the rooms are made again for it.
    index.update(&snapshot(marked_with(server(), &[])), false);
    assert!(
        room(&index, "11")
            .allowed
            .contains(Permission::SendMessages)
    );
}

/// Risk R2 of the backend design: rooms made once must follow the roles,
/// this account's roles, overwrites and a timeout.
#[test]
fn the_index_makes_rooms_again_as_roles_overwrites_and_timeouts_change() {
    let mut index = Index::default();
    let first = marked_with(server(), &[]);
    index.update(&snapshot(first.clone()), false);
    let shared = |index: &Index| {
        let id = room_id(GUILD, "11");
        index.rooms().find(|room| room.id == id).unwrap().clone()
    };
    let general = shared(&index);
    // The same server and marks: the same rooms.
    index.update(&snapshot(first.clone()), false);
    assert!(Arc::ptr_eq(&shared(&index), &general));

    // This account given Mods: its marks change.
    let modded = MarkedServer {
        marks: Arc::new(ServerMarks {
            roles: vec![MODS.into()],
            ..(*first.marks).clone()
        }),
        ..first.clone()
    };
    index.update(&snapshot(modded.clone()), false);
    assert!(
        room(&index, "11")
            .allowed
            .contains(Permission::ManageMessages)
    );

    // @everyone loses Send Messages: the server changes.
    let mut quiet = (*modded.server).clone();
    Arc::make_mut(&mut quiet.roles).insert(GUILD.into(), VIEW_CHANNEL | READ_MESSAGE_HISTORY);
    let quiet = MarkedServer {
        server: Arc::new(quiet),
        ..modded.clone()
    };
    index.update(&snapshot(quiet), false);
    assert!(
        !room(&index, "11")
            .allowed
            .contains(Permission::SendMessages)
    );

    // An overwrite on #general for Mods takes Manage Messages away.
    let mut overwritten = (*modded.server).clone();
    overwritten.text_channels[0].overwrites = Arc::new(vec![deny(MODS, MANAGE_MESSAGES)]);
    let overwritten = MarkedServer {
        server: Arc::new(overwritten),
        ..modded.clone()
    };
    index.update(&snapshot(overwritten), false);
    assert!(
        !room(&index, "11")
            .allowed
            .contains(Permission::ManageMessages)
    );

    // A timeout leaves only viewing and reading.
    let timed_out = MarkedServer {
        server: Arc::new(Server {
            my_timeout: Some(Timeout {
                user: ME.into(),
                until: u64::MAX,
            }),
            ..(*modded.server).clone()
        }),
        ..modded.clone()
    };
    index.update(&snapshot(timed_out), false);
    assert_eq!(
        room(&index, "11").allowed,
        Permission::ViewChannel | Permission::ReadHistory
    );
    // Its end gives the rest back.
    index.update(&snapshot(modded), false);
    assert!(
        room(&index, "11")
            .allowed
            .contains(Permission::SendMessages)
    );
}
