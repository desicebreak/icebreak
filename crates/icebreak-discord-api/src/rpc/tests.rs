use super::*;
use crate::own_activity::merge;

#[cfg(target_os = "linux")]
use {std::os::unix::fs::PermissionsExt, tokio::net::UnixListener};

#[cfg(target_os = "linux")]
struct Directory(PathBuf);
#[cfg(target_os = "linux")]
impl Directory {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "icebreak-rpc-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
#[cfg(target_os = "linux")]
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn converts_sdk_fields_and_uses_the_handshakes_application() {
    let title = "Resident Evil 2: DualShock Ver.";
    let assets = asset_lookup(&json!([{"name":"cover","id":"1234"}])).unwrap();
    let shown = normalize(
        &json!({"name":title,"application_id":"999","state":"In game",
        "timestamps":{"start":1700000000_u64,"end":1700000123000_u64},
        "assets":{"large_image":"cover","small_image":"5678","large_text":"Hover"},
        "buttons":[{"label":"Website","url":"https://example.com"}],
        "metadata":{"injected":true},"id":"spoof"}),
        "42",
        "CheevoPresence",
        Some(&assets),
        &Assets::new(),
    )
    .unwrap();
    assert_eq!(shown["type"], 0);
    assert_eq!(shown["name"], title);
    assert_eq!(shown["application_id"], "42");
    assert_eq!(
        shown["timestamps"],
        json!({"start":1700000000000_u64,"end":1700000123000_u64})
    );
    assert_eq!(shown["assets"]["large_image"], "1234");
    assert_eq!(shown["assets"]["small_image"], "5678");
    assert_eq!(shown["buttons"], json!(["Website"]));
    assert_eq!(
        shown["metadata"],
        json!({"button_urls":["https://example.com"]})
    );
    assert!(shown.get("id").is_none());
}

#[test]
fn uses_the_games_name_or_else_the_registered_one() {
    let registered = "Game";
    let longest = "é".repeat(128);
    let assets = Assets::new();
    for (activity, expected) in [
        (json!({}), registered),
        (json!({"name":null}), registered),
        (json!({"name":" "}), " "),
        (json!({"name":"X"}), "X"),
        (json!({"name":longest}), longest.as_str()),
    ] {
        let shown = normalize(&activity, "42", registered, None, &assets).unwrap();
        assert_eq!(shown["name"], expected, "{activity}");
    }
    for activity in [
        json!({"name":42}),
        json!({"name":""}),
        json!({"name":"é".repeat(129)}),
    ] {
        assert!(
            normalize(&activity, "42", registered, None, &assets).is_err(),
            "{activity}"
        );
    }
}

#[test]
fn shows_images_given_by_address_through_the_media_proxy() {
    let images = external_lookup(&json!([{"url":"https://example.com/cover.png",
        "external_asset_path":"external/abc/https/example.com/cover.png"}]))
    .unwrap();
    let activity = json!({"assets":{"large_image":"https://example.com/cover.png"}});
    let shown = normalize(&activity, "42", "Game", None, &images).unwrap();
    assert_eq!(
        shown["assets"]["large_image"],
        "mp:external/abc/https/example.com/cover.png"
    );
}

#[test]
fn unavailable_images_preserve_activity_and_other_assets() {
    for image in ["unknown", "", "https://example.com/missing.png"] {
        let activity = json!({
            "details":"Project", "state":"Editing", "timestamps":{"start":1700000000_u64},
            "assets":{"large_image":image,"large_text":"Missing","small_image":"42","small_text":"DAW"}
        });
        let shown = normalize(&activity, "11", "Game", None, &Assets::new()).unwrap();
        assert_eq!(shown["details"], "Project");
        assert_eq!(shown["state"], "Editing");
        assert_eq!(shown["timestamps"]["start"], 1700000000000_u64);
        assert_eq!(
            shown["assets"],
            json!({"large_text":"Missing","small_image":"42","small_text":"DAW"})
        );
    }
}

#[test]
fn keeps_a_music_players_track_and_display_preference() {
    // The wire fields used by Liner's @xhayper/discord-rpc client.
    let shown = normalize(
        &json!({
            "name":"Artist", "type":2, "details":"Track", "state":"Artist",
            "status_display_type":1,
            "timestamps":{"start":1700000000_u64,"end":1700000180_u64},
            "buttons":[{"label":"Listen on Liner","url":"https://link.tryliner.fun/track?id=1"}]
        }),
        "1561339119617974362",
        "Liner",
        None,
        &Assets::new(),
    )
    .unwrap();
    assert_eq!(shown["type"], 2);
    assert_eq!(shown["name"], "Artist");
    assert_eq!(shown["details"], "Track");
    assert_eq!(shown["state"], "Artist");
    assert_eq!(shown["status_display_type"], 1);
    assert_eq!(shown["timestamps"]["end"], 1700000180000_u64);
    assert_eq!(shown["buttons"][0], "Listen on Liner");
}

#[test]
fn rotating_covers_keeps_the_current_activities_cached_artist_image() {
    let artist = "https://example.com/artist.png";
    let cover = "https://example.com/new-cover.png";
    let mut images = Assets::from([(artist.into(), "mp:artist".into())]);
    for n in 1..KEPT_IMAGES {
        images.insert(
            format!("https://example.com/old-{n}.png"),
            format!("mp:old-{n}"),
        );
    }
    let activity = json!({"type":2,"assets":{"large_image":cover,"small_image":artist}});
    remember_images(
        &mut images,
        Assets::from([(cover.into(), "mp:external/new-cover".into())]),
        &activity["assets"],
    );
    let shown = normalize(&activity, "42", "Liner", None, &images).unwrap();
    assert_eq!(shown["assets"]["small_image"], "mp:artist");
    assert_eq!(shown["assets"]["large_image"], "mp:external/new-cover");
    assert_eq!(images.len(), 2);
}

#[test]
fn rejects_invalid_activity_without_losing_the_previous_one() {
    for value in [
        json!([]),
        json!({"type":4}),
        json!({"type":"0"}),
        json!({"state":42}),
        json!({"details":"a".repeat(129)}),
        json!({"timestamps":{"start":-1}}),
        json!({"assets":{"large_image":42}}),
        json!({"buttons":[{"label":"Click","url":"javascript:alert(1)"}]}),
    ] {
        assert!(
            normalize(&value, "42", "Game", None, &Assets::new()).is_err(),
            "{value}"
        );
    }
    for kind in [0, 2, 3, 5] {
        assert!(normalize(&json!({"type":kind}), "42", "Game", None, &Assets::new()).is_ok());
    }
}

#[test]
fn merging_keeps_custom_status_and_availability_and_replaces_stale_games() {
    let custom = json!({"type":4,"name":"Custom Status","state":"Tea"});
    let mut presence = json!({"status":"dnd","since":123,"afk":true,
        "activities":[custom,{"type":0,"name":"Old game"}]});
    let song = json!({"type":2,"name":"Spotify"});
    merge(
        &mut presence,
        Some(&json!({"type":0,"name":"Game"})),
        Some(&song),
    );
    assert_eq!(presence["activities"].as_array().unwrap().len(), 3);
    assert_eq!(presence["activities"][1]["name"], "Game");
    assert_eq!(presence["activities"][2], song, "the music goes last");
    merge(&mut presence, None, None);
    assert_eq!(
        presence,
        json!({"status":"dnd","since":123,"afk":true,"activities":[custom]})
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn leaves_live_sockets_alone_and_reclaims_stale_ones() {
    let directory = Directory::new();
    let existing = UnixListener::bind(directory.0.join("discord-ipc-0")).unwrap();
    let first = Socket::bind(&directory.0).await.unwrap();
    assert!(first.path.ends_with("discord-ipc-1"));
    let second = Socket::bind(&directory.0).await.unwrap();
    assert!(second.path.ends_with("discord-ipc-2"));
    assert_eq!(
        std::fs::metadata(&first.path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    drop(first);
    assert!(!directory.0.join("discord-ipc-1").exists());
    drop(existing);
    let reclaimed = Socket::bind(&directory.0).await.unwrap();
    assert!(reclaimed.path.ends_with("discord-ipc-0"));
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn does_not_remove_a_replacement_or_follow_a_lock_symlink() {
    let directory = Directory::new();
    let target = directory.0.join("keep");
    std::fs::write(&target, b"keep me").unwrap();
    std::os::unix::fs::symlink(&target, directory.0.join("icebreak-discord-ipc-0.lock")).unwrap();
    let socket = Socket::bind(&directory.0).await.unwrap();
    assert!(socket.path.ends_with("discord-ipc-1"));
    std::fs::remove_file(&socket.path).unwrap();
    std::fs::write(&socket.path, b"replacement").unwrap();
    let path = socket.path.clone();
    drop(socket);
    assert_eq!(std::fs::read(path).unwrap(), b"replacement");
    assert_eq!(std::fs::read(target).unwrap(), b"keep me");
}

#[tokio::test]
async fn framing_handles_partial_reads_and_rejects_oversize_before_allocating() {
    let (mut client, mut server) = tokio::io::duplex(64);
    let writer = tokio::spawn(async move {
        for byte in [1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}'] {
            client.write_all(&[byte]).await.unwrap();
            tokio::task::yield_now().await;
        }
        client.write_u32_le(1).await.unwrap();
        client.write_u32_le(MAX_PACKET as u32 + 1).await.unwrap();
    });
    assert_eq!(read(&mut server).await.unwrap(), (1, b"{}".to_vec()));
    assert!(
        read(&mut server)
            .await
            .unwrap_err()
            .to_string()
            .contains("too large")
    );
    writer.await.unwrap();
}

#[tokio::test]
async fn framing_keeps_partial_headers_and_payloads_when_a_lookup_finishes() {
    let (mut client, mut stream) = tokio::io::duplex(64);
    let mut packets = Packets::default();
    let frame = [1, 0, 0, 0, 4, 0, 0, 0, b't', b'e', b's', b't'];
    for part in [&frame[..3], &frame[3..10]] {
        client.write_all(part).await.unwrap();
        // The HTTP side wins select! while a partial packet is buffered.
        let reading = packets.read(&mut stream);
        tokio::pin!(reading);
        assert!(futures_util::poll!(&mut reading).is_pending());
    }
    client.write_all(&frame[10..]).await.unwrap();
    assert_eq!(
        packets.read(&mut stream).await.unwrap(),
        (1, b"test".to_vec())
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn newer_activity_supersedes_a_pending_image_lookup() {
    use tokio::net::{TcpListener, UnixStream};

    let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut api = Api::anonymous().unwrap();
    api.base = format!("http://{}", http.local_addr().unwrap());
    let (looking_up, mut lookup_started) = watch::channel(false);
    let (release, released) = watch::channel(false);
    let http_worker = tokio::spawn(async move {
        loop {
            let (mut stream, _) = http.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(stream.read_u8().await.unwrap());
            }
            let body = if request.starts_with(b"POST /applications/22/external-assets ") {
                // Discord holds the image lookup back, as behind a rate limit.
                looking_up.send_replace(true);
                released.clone().wait_for(|go| *go).await.unwrap();
                r#"[{"url":"https://example.com/cover.png","external_asset_path":"external/cover"}]"#
            } else {
                r#"{"name":"Fixture"}"#
            };
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            if stream.write_all(head.as_bytes()).await.is_ok() {
                let _ = stream.write_all(body.as_bytes()).await;
            }
        }
    });
    let (_snapshots, snapshots) = watch::channel(Arc::new(Snapshot {
        status: Status::Online,
        user_id: Some("42".into()),
        ..Default::default()
    }));
    let (updates, mut published) = mpsc::channel(32);
    let (mut app, served) = UnixStream::pair().unwrap();
    let server = tokio::spawn(connection(served, Arc::new(api), snapshots, updates, 1));

    let handshake = serde_json::to_vec(&json!({"v":1,"client_id":"22"})).unwrap();
    write(&mut app, 0, &handshake).await.unwrap();
    let (_, ready) = read(&mut app).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&ready).unwrap()["evt"],
        "READY"
    );
    let set = |nonce: &str, assets: Value| {
        serde_json::to_vec(&json!({"cmd":"SET_ACTIVITY","nonce":nonce,
            "args":{"pid":2,"activity":{"details":nonce,"assets":assets}}}))
        .unwrap()
    };
    write(
        &mut app,
        1,
        &set(
            "cover",
            json!({"large_image":"https://example.com/cover.png"}),
        ),
    )
    .await
    .unwrap();
    tokio::time::timeout(
        Duration::from_secs(1),
        lookup_started.wait_for(|started| *started),
    )
    .await
    .unwrap()
    .unwrap();
    // These updates must be acknowledged before the old lookup is released.
    let nonces: Vec<String> = (0..6).map(|n| format!("update-{n}")).collect();
    for nonce in &nonces {
        write(&mut app, 1, &set(nonce, json!({}))).await.unwrap();
    }
    for nonce in std::iter::once("cover").chain(nonces.iter().map(String::as_str)) {
        let (opcode, payload) = tokio::time::timeout(Duration::from_secs(2), read(&mut app))
            .await
            .expect("the app gets an answer")
            .expect("the connection stays open");
        assert_eq!(opcode, 1);
        let answer: Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(answer["nonce"], nonce);
        assert!(answer["evt"].is_null(), "{answer}");
        assert_eq!(answer["data"]["details"], nonce);
    }
    for nonce in std::iter::once("cover").chain(nonces.iter().map(String::as_str)) {
        let (_, Update::Activity(Some(activity))) = published.try_recv().unwrap() else {
            panic!("expected a text activity");
        };
        assert_eq!(activity["details"], nonce);
        assert!(activity.get("assets").is_none());
    }
    release.send_replace(true);
    assert!(
        tokio::time::timeout(Duration::from_millis(100), published.recv())
            .await
            .is_err()
    );
    drop(app);
    tokio::time::timeout(Duration::from_secs(1), server)
        .await
        .unwrap()
        .unwrap()
        .ok();
    http_worker.abort();
}
