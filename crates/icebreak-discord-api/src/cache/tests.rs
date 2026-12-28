use std::io::{Read, Seek};

use serde_json::json;

use super::{media::write_bytes, *};
use crate::service::{Account, Conversation};
use icebreak_discord_proto::{
    marked::{ChannelMarks, MarkedServer, ServerMarks},
    ready::{Channel, Server},
};

const KEY: Key = [1; 32];

// One test for global DB state, since the database and login are process-wide.
#[test]
fn keeps_the_account_messages_and_pictures_for_their_login() {
    let directory = tempfile::tempdir().unwrap();
    keep_in(directory.path().to_path_buf());
    assert!(
        load("token", Some(KEY)).snapshot.servers.is_empty(),
        "nothing yet"
    );
    let snapshot = Snapshot {
        status: Status::Online,
        user_id: Some("1".into()),
        account: Some(Account {
            username: String::new(),
            name: "Alice".into(),
            avatar: "a.png".into(),
            decoration: None,
            nameplate: None,
            premium_type: 0,
            mfa_enabled: false,
            has_email: true,
            nsfw_allowed: false,
            nsfw_commands_in_dms: false,
        }),
        servers: vec![MarkedServer::marked(
            Server {
                id: "10".into(),
                name: "Server".into(),
                text_channels: vec![Channel {
                    id: "11".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ServerMarks {
                muted: true,
                ..Default::default()
            },
            |_| ChannelMarks {
                unread: true,
                mentions: 2,
                ..Default::default()
            },
        )],
        conversations: vec![Arc::new(Conversation {
            id: "20".into(),
            call: true,
            ..Default::default()
        })],
        ..Default::default()
    };
    let mut names = Names::default();
    names.learn_member(
        "10",
        &json!({"user": {"id": "2", "global_name": "Bob"}, "nick": "Bobby", "roles": ["30"]}),
    );
    save(
        &db().unwrap(),
        &snapshot,
        &RwLock::new(names),
        &[],
        &ClientState::default(),
        &SavedUnreads::default(),
    )
    .unwrap();
    let shown = load("token", Some(KEY));
    assert_eq!(shown.snapshot.status, Status::Connecting);
    assert_eq!(shown.snapshot.account.unwrap().name, "Alice");
    assert_eq!(shown.snapshot.servers[0].name, "Server");
    assert_eq!(shown.snapshot.servers, snapshot.servers);
    assert!(
        !shown.snapshot.conversations[0].call,
        "calls are over by now"
    );
    assert_eq!(shown.names.name("10", "2"), Some("Bobby"));
    // Encrypted in fjall: raw stored bytes do not contain plaintext, and another key fails.
    let raw = db()
        .unwrap()
        .get(&db().unwrap().meta, META_ACCOUNT)
        .unwrap();
    assert!(!raw.windows(5).any(|window| window == b"Alice"));
    assert!(load("token", Some([2; 32])).snapshot.servers.is_empty());
    assert!(load("token", None).snapshot.servers.is_empty());
    load("token", Some(KEY));

    // Build number round-trips in fjall.
    keep_build_number(424_242);
    assert_eq!(build_number(), Some(424_242));

    // Profiles, in a server and outside any.
    let bob = |name: &str| Profile {
        user_id: "2".into(),
        name: name.into(),
        ..Default::default()
    };
    save_profile("10", "2", &bob("Bobby"));
    save_profile(icebreak_discord_proto::ready::PRIVATE, "2", &bob("Bob"));
    assert_eq!(profile("10", "2"), Some(bob("Bobby")));
    assert_eq!(
        profile(icebreak_discord_proto::ready::PRIVATE, "2"),
        Some(bob("Bob"))
    );
    assert_eq!(profile("11", "2"), None);
    assert_eq!(profile("10", "../2"), None);

    // The favourite GIFs.
    assert_eq!(favorite_gifs(), None);
    let favorite = icebreak_discord_proto::gifs::Favorite {
        url: "https://klipy.com/gifs/cat-1".into(),
        src: "https://static.klipy.com/cat.webp".into(),
        width: 200,
        height: 100,
        order: 1,
        ..Default::default()
    };
    keep_favorite_gifs(std::slice::from_ref(&favorite));
    assert_eq!(favorite_gifs(), Some(vec![favorite]));

    // Their thumbnails, made from a download or written.
    let (gif, video) = (
        "https://media.tenor.com/a.gif",
        "https://media.tenor.com/b.mp4",
    );
    assert_eq!(kept_gif(gif), None);
    let (downloaded, mut output) = gif_download(gif).unwrap();
    std::io::Write::write_all(&mut output, b"gif").unwrap();
    drop(output);
    let kept = keep_gif(gif, KeptGif::File(&downloaded)).unwrap();
    assert!(!downloaded.exists());
    assert_eq!(kept_gif(gif), Some(kept.clone()));
    assert_eq!(std::fs::read(&kept).unwrap(), b"gif");
    keep_gif(video, KeptGif::Bytes(b"webm")).unwrap();
    assert_eq!(std::fs::read(kept_gif(video).unwrap()).unwrap(), b"webm");

    // Avatars and the media proxy's previews.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    runtime.block_on(async {
        let avatar = "https://cdn.discordapp.com/avatars/1/abc.png?size=128";
        let preview = "https://media.discordapp.net/attachments/2/3/a.png?ex=1&is=2&hm=3&width=400";
        let resigned =
            "https://media.discordapp.net/attachments/2/3/a.png?ex=7&is=8&hm=9&width=400";
        let original = "https://cdn.discordapp.com/attachments/2/3/a.png";
        keep_picture(avatar, b"avatar".to_vec()).await;
        keep_picture(preview, b"preview".to_vec()).await;
        keep_picture(original, b"original".to_vec()).await;
        assert_eq!(picture(avatar).await.as_deref(), Some(&b"avatar"[..]));
        assert_eq!(picture(resigned).await.as_deref(), Some(&b"preview"[..]));
        assert_eq!(picture(original).await, None);
        assert!(open_picture(preview, 6).is_none());
        assert!(open_picture(original, 100).is_none());
        let mut reader = open_picture(resigned, 7).unwrap();
        let mut clear = [0; 7];
        reader.read_exact(&mut clear).unwrap();
        assert_eq!(&clear, b"preview");
        let mut old = open_picture(avatar, 6).unwrap();
        keep_picture(avatar, b"new".to_vec()).await;
        let mut first = Vec::new();
        old.read_to_end(&mut first).unwrap();
        assert_eq!(first, b"avatar");
        assert_eq!(picture(avatar).await.as_deref(), Some(&b"new"[..]));
        let (Some(KeptPicture::Plain(avatar)), Some(kept)) =
            (kept_picture(avatar), kept_picture(preview))
        else {
            panic!("the avatar is plain");
        };
        assert_eq!(std::fs::read(avatar).unwrap(), b"new");
        assert!(matches!(kept, KeptPicture::Sealed(_)));
        assert!(
            !std::fs::read(kept.file())
                .unwrap()
                .windows(7)
                .any(|window| window == b"preview")
        );
        assert_eq!(kept.length(), Some(7));
        let mut opened = kept.open().unwrap();
        opened.seek(std::io::SeekFrom::Start(3)).unwrap();
        let mut rest = String::new();
        opened.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "view");
    });

    // Discord refreshed the login: what's kept is the new one's.
    relogin("token", "refreshed");
    assert_eq!(
        load("refreshed", Some(KEY)).snapshot.servers[0].name,
        "Server"
    );
    assert_eq!(profile("10", "2"), Some(bob("Bobby")));
    assert!(favorite_gifs().is_some());

    // Another login sees none of it, and old account records are cleared.
    assert!(load("token", Some(KEY)).snapshot.servers.is_empty());
    assert!(
        db().unwrap()
            .get(&db().unwrap().meta, META_ACCOUNT)
            .is_none()
    );
    assert!(load("another", Some(KEY)).snapshot.servers.is_empty());
    assert_eq!(profile("10", "2"), None);
    assert_eq!(favorite_gifs(), None);

    // GIF home and sticker packs round-trip and are cleared by forget().
    load("token", Some(KEY));
    let home = KeptHome {
        fetched: 1_700_000_000_000,
        terms: vec![KeptTerm {
            name: "happy".into(),
            src: "https://static.klipy.com/happy.webp".into(),
        }],
        preview: Some(KeptHomeGif {
            url: "https://klipy.com/gifs/trend".into(),
            src: "https://static.klipy.com/trend.webp".into(),
            ..Default::default()
        }),
    };
    keep_gif_home_answer(&home);
    assert_eq!(gif_home_answer(), Some(home));
    let packs = vec![icebreak_discord_proto::stickers::Collection {
        id: "1".into(),
        name: "Wumpus".into(),
        cover: String::new(),
        stickers: vec![icebreak_discord_proto::stickers::Sticker {
            id: "10".into(),
            name: "Wave".into(),
            format: 1,
            unavailable: false,
            tags: String::new(),
        }],
    }];
    keep_sticker_packs(packs.clone());
    let kept_packs = sticker_packs().expect("the packs read back");
    assert_eq!(kept_packs.packs, packs);
    assert!(sticker_packs_are_fresh(kept_packs.fetched));
    assert!(!sticker_packs_are_fresh(
        kept_packs.fetched.saturating_sub(STICKER_PACKS_FRESH + 1)
    ));
    std::fs::create_dir_all(media::gif_home().unwrap()).unwrap();
    forget();
    assert!(load("token", Some(KEY)).snapshot.servers.is_empty());
    assert_eq!(favorite_gifs(), None);
    assert!(!media::pictures().unwrap().exists() && !media::previews().unwrap().exists());
    assert_eq!(kept_gif(gif), None);
    assert!(!media::gif_home().unwrap().exists());
    assert_eq!(gif_home_answer(), None);
    assert!(
        sticker_packs().is_none(),
        "unlinking deletes the sticker packs"
    );
    // Drop global handle before tempdir cleanup.
    *lock(&DB) = None;
}

#[test]
fn gif_home_freshness_expires_after_a_day() {
    let now = now();
    assert!(gif_home_is_fresh(now), "an answer from now is fresh");
    assert!(
        !gif_home_is_fresh(now.saturating_sub(GIF_HOME_FRESH)),
        "one from a day ago is not"
    );
}

#[test]
fn only_a_gone_gif_is_left_out_and_only_for_a_while() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("test.skip");
    assert!(!gif_markers::left_out(&path));
    // Earlier versions marked large ones, which are fetched now.
    for large in [&[][..], &[1]] {
        std::fs::write(&path, large).unwrap();
        assert!(!gif_markers::left_out(&path));
    }
    // One that's gone for a week, and one its host refuses for a day.
    for (why, days) in [(2, 7), (3, 1)] {
        std::fs::write(&path, [why]).unwrap();
        let marker = std::fs::File::options().write(true).open(&path).unwrap();
        for (hours, out) in [(0, true), (days * 24 - 1, true), (days * 24 + 1, false)] {
            let since = std::time::Duration::from_secs(hours * 60 * 60);
            marker
                .set_modified(std::time::SystemTime::now() - since)
                .unwrap();
            assert_eq!(gif_markers::left_out(&path), out, "{why} after {hours} h");
            // The picker leaves it out until it's had, however long that takes.
            assert!(gif_markers::lasts(&path).is_some());
        }
    }
}

#[test]
fn keeps_only_the_thumbnails_of_the_favourites_it_is_given() {
    let one = "https://media.tenor.com/one.gif";
    let two = "https://media.tenor.com/two.gif";
    let directory = tempfile::tempdir().unwrap();
    let kept = |url: &str| directory.path().join(hash(url));
    std::fs::write(kept(one), [1, 2, 3]).unwrap();
    std::fs::write(kept(two), [4, 5, 6]).unwrap();
    let downloading = kept(one).with_extension("7.download");
    std::fs::write(&downloading, [7]).unwrap();
    std::fs::write(kept(one).with_extension("skip"), []).unwrap();
    std::fs::write(kept(two).with_extension("skip"), []).unwrap();
    media::retain_gifs_in(directory.path(), &[one.to_owned()]);
    assert!(kept(one).is_file(), "a favourite's thumbnail stays");
    assert!(!kept(two).exists(), "an unfavourited one goes");
    assert!(downloading.is_file(), "a download stays");
    assert!(kept(one).with_extension("skip").is_file());
    assert!(!kept(two).with_extension("skip").exists());
}

#[test]
fn saves_again_after_its_folder_is_deleted() {
    let data = tempfile::tempdir().unwrap();
    let sub = data.path().join("inner");
    let file = sub.join("discord-pictures").join("picture");
    write_bytes(&file, b"one").unwrap();
    std::fs::remove_dir_all(&sub).unwrap();
    write_bytes(&file, b"two").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"two");
}

#[test]
fn prunes_the_least_lately_used_files() {
    let directory = tempfile::tempdir().unwrap();
    let now = std::time::SystemTime::now();
    for (index, name) in ["a", "b", "c", "d", "e"].iter().enumerate() {
        let file = directory.path().join(name);
        std::fs::write(&file, [0; 100]).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(now - Duration::from_secs(100 - index as u64 * 10))
            .unwrap();
    }
    let left = || {
        let mut left: Vec<_> = std::fs::read_dir(directory.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        left
    };
    media::prune(directory.path(), 480, usize::MAX);
    assert_eq!(left(), ["c", "d", "e"]);
    media::prune(directory.path(), u64::MAX, 2);
    assert_eq!(left(), ["e"]);
    std::fs::write(directory.path().join("f.partial"), [0; 200]).unwrap();
    media::prune_files(directory.path(), 50, usize::MAX, true);
    assert_eq!(left(), ["f.partial"]);
    media::prune(directory.path(), 50, usize::MAX);
    assert!(left().is_empty());
}

/// The same picture downloaded twice at once is kept twice at once.
#[test]
fn writers_of_the_same_file_at_once_leave_one_whole() {
    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("made").join("picture");
    let start = std::sync::Barrier::new(8);
    std::thread::scope(|scope| {
        for writer in 0..8u8 {
            let (file, start) = (&file, &start);
            scope.spawn(move || {
                start.wait();
                for _ in 0..50 {
                    write_bytes(file, &vec![writer; 100_000]).unwrap();
                }
            });
        }
    });
    let kept = std::fs::read(&file).unwrap();
    assert_eq!(kept.len(), 100_000);
    assert!(kept.iter().all(|&byte| byte == kept[0]), "one writer's");
    let left = std::fs::read_dir(file.parent().unwrap()).unwrap().count();
    assert_eq!(left, 1, "nothing half-written stays");
}

#[test]
#[cfg(unix)]
fn media_folders_are_readable_only_by_their_owner() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("discord-gif-home").join("kept");
    media::private_folder(&folder).unwrap();
    for made in [folder.parent().unwrap(), folder.as_path()] {
        let mode = std::fs::metadata(made).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{}", made.display());
    }
}
