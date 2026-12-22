//! The account: its session, status, games and activity.

use super::*;

mod password_login;
mod reports_a_rejected_qr;
mod saved_messages;
mod status_custom_status_and;

use reports_a_rejected_qr::*;

/// A real SDK-shaped IPC exchange all the way to the fake Gateway, while
/// Alice has a custom status. The normal service runner opts in with a private
/// directory so this test never takes the desktop's Discord IPC socket.
#[cfg(target_os = "linux")]
async fn plays_through_rpc(discord: &Discord, server: &str, directory: &std::path::Path) {
    use serde_json::{Value, json};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::UnixStream,
    };

    struct GameProcess {
        child: std::process::Child,
        _directory: tempfile::TempDir,
    }
    impl Drop for GameProcess {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
    let mut detected = if let Some(cache) = std::env::var_os("ICEBREAK_DISCORD_GAMES_CACHE") {
        let executable = std::env::current_exe().unwrap();
        let directory = tempfile::tempdir_in(executable.parent().unwrap()).unwrap();
        let game = directory.path().join("icebreak_detected_game");
        std::fs::hard_link(executable, &game).unwrap();
        let child = std::process::Command::new(game)
            .args(["--exact", "waits_as_detected_game", "--ignored"])
            .env("ICEBREAK_TEST_DETECTED_GAME", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let process = GameProcess {
            child,
            _directory: directory,
        };
        presence_where(server, |p| {
            p["activities"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["name"] == "Detected Fixture"))
        })
        .await;
        let cache = std::path::PathBuf::from(cache);
        let (rules, etag) = icebreak_discord_api::game_detection::inspect_cache(&cache)
            .expect("game catalogue should be cached in fjall");
        assert!(rules > 0, "compacted game rules persisted in fjall");
        assert_eq!(
            etag.as_deref(),
            Some(r#"W/"fixture-games""#),
            "the CDN's version, to ask with tomorrow"
        );
        Some(process)
    } else {
        None
    };

    async fn send(stream: &mut UnixStream, opcode: u32, value: Value) {
        let payload = serde_json::to_vec(&value).unwrap();
        stream.write_u32_le(opcode).await.unwrap();
        stream.write_u32_le(payload.len() as u32).await.unwrap();
        stream.write_all(&payload).await.unwrap();
    }
    async fn receive(stream: &mut UnixStream) -> Value {
        timeout(Duration::from_secs(20), async {
            assert_eq!(stream.read_u32_le().await.unwrap(), 1);
            let size = stream.read_u32_le().await.unwrap();
            assert!(size <= 65536);
            let mut payload = vec![0; size as usize];
            stream.read_exact(&mut payload).await.unwrap();
            serde_json::from_slice(&payload).unwrap()
        })
        .await
        .unwrap()
    }
    async fn connect(directory: &std::path::Path) -> UnixStream {
        let mut stream = UnixStream::connect(directory.join("discord-ipc-0"))
            .await
            .unwrap();
        send(
            &mut stream,
            0,
            json!({"v":1,"client_id":"123456789012345678"}),
        )
        .await;
        assert_eq!(receive(&mut stream).await["evt"], "READY");
        stream
    }
    let mut first = connect(directory).await;
    // PING is an opaque IPC payload and must be echoed as PONG.
    send(&mut first, 3, json!({"ping":1})).await;
    assert_eq!(first.read_u32_le().await.unwrap(), 4);
    let size = first.read_u32_le().await.unwrap();
    let mut pong = vec![0; size as usize];
    first.read_exact(&mut pong).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&pong).unwrap(),
        json!({"ping":1})
    );
    let activity = json!({"details":"In a match","timestamps":{"start":1700000000_u64},
        "assets":{"large_image":"game_cover","large_text":"Fixture",
            "small_image":"https://example.com/badge.png"},
        "buttons":[{"label":"Website","url":"https://example.com/game"}]});
    send(
        &mut first,
        1,
        json!({"cmd":"SET_ACTIVITY","nonce":"game","args":{"pid":42,"activity":activity}}),
    )
    .await;
    let response = receive(&mut first).await;
    assert_eq!(response["nonce"], "game");
    assert!(response["evt"].is_null());
    assert_eq!(response["data"]["name"], "Fixture Game");
    presence_where(server, |presence| {
        let activities = presence["activities"].as_array().unwrap();
        activities
            .iter()
            .any(|a| a["type"] == 4 && a["state"] == "Testing Icebreak")
            && activities.iter().any(|a| {
                a["name"] == "Fixture Game"
                    && a["application_id"] == "123456789012345678"
                    && a["timestamps"]["start"] == 1700000000000_u64
                    && a["assets"]["large_image"] == "123456789012345679"
                    && a["assets"]["small_image"]
                        == "mp:external/fixture/https/example.com/badge.png"
                    && a["metadata"]["button_urls"][0] == "https://example.com/game"
            })
    })
    .await;
    send(
        &mut first,
        1,
        json!({"cmd":"SET_ACTIVITY","nonce":"invalid",
        "args":{"pid":42,"activity":{"type":4,"state":"Cannot replace custom status"}}}),
    )
    .await;
    let refused = receive(&mut first).await;
    assert_eq!(refused["evt"], "ERROR");
    assert_eq!(refused["nonce"], "invalid");

    let mut second = connect(directory).await;
    send(
        &mut second,
        1,
        json!({"cmd":"SET_ACTIVITY","nonce":"second",
        "args":{"pid":43,"activity":{"details":"Second game"}}}),
    )
    .await;
    assert!(receive(&mut second).await["evt"].is_null());
    presence_where(server, |p| {
        p["activities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["details"] == "Second game")
    })
    .await;
    // Explicit clear restores the other connected application.
    send(
        &mut second,
        1,
        json!({"cmd":"SET_ACTIVITY","nonce":"clear","args":{"pid":43,"activity":null}}),
    )
    .await;
    assert!(receive(&mut second).await["data"].is_null());
    presence_where(server, |p| {
        p["activities"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["details"] == "In a match")
    })
    .await;
    drop(second);
    // Disconnect without a clear must remove the game, preserving custom status.
    drop(first);
    if detected.is_some() {
        use icebreak_discord_api::game_detection::custom_games::{self, CustomGame};
        custom_games::set(vec![CustomGame {
            executable: "icebreak_detected_game".into(),
            name: "My custom game".into(),
        }]);
        presence_where(server, |p| {
            p["activities"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["name"] == "My custom game"))
        })
        .await;
        // The account's menu shows the same game.
        snapshot_where(discord, |snapshot| {
            snapshot
                .playing
                .as_ref()
                .is_some_and(|playing| playing.name == "My custom game")
        })
        .await;
        let mut disabled_client = connect(directory).await;
        send(&mut disabled_client, 1, json!({"cmd":"SET_ACTIVITY","nonce":"before-disable","args":{"pid":44,"activity":{"details":"Before disabling"}}})).await;
        receive(&mut disabled_client).await;
        presence_where(server, |p| {
            p["activities"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["details"] == "Before disabling"))
        })
        .await;
        discord.set_show_game(false).await.unwrap();
        presence_where(server, |p| {
            p["activities"]
                .as_array()
                .is_some_and(|a| a.len() == 1 && a[0]["type"] == 4)
        })
        .await;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while directory.join("discord-ipc-0").exists() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "disabled RPC must release its socket"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let mut byte = [0];
        assert_eq!(
            timeout(Duration::from_secs(5), disabled_client.read(&mut byte))
                .await
                .unwrap()
                .unwrap(),
            0
        );
        snapshot_where(discord, |snapshot| {
            !snapshot.show_game && snapshot.playing.is_none()
        })
        .await;
        discord.set_show_game(true).await.unwrap();
        presence_where(server, |p| {
            p["activities"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["name"] == "My custom game"))
        })
        .await;
        custom_games::set(Vec::new());
        drop(connect(directory).await);
        presence_where(server, |p| {
            p["activities"]
                .as_array()
                .is_some_and(|a| a.iter().any(|a| a["name"] == "Detected Fixture"))
        })
        .await;
        // With no RPC clients left, stopping the actual detected process
        // eventually removes the game, preserving Alice's custom status.
        drop(detected.take());
    }
    presence_where(server, |p| {
        p["activities"]
            .as_array()
            .is_some_and(|a| a.len() == 1 && a[0]["type"] == 4)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn plugin_activity_changes_follow_request_order_and_ownership() {
    use icebreak_discord_api::plugin_activity::PluginActivity;
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start("plugin_activity_changes_follow_request_order_and_ownership").await;
    snapshot_where(&discord, |snapshot| snapshot.custom_status.is_some()).await;
    let set = |owner: &str, name: &str| {
        discord.set_plugin_activity(
            owner,
            Some(PluginActivity {
                name: name.into(),
                ..Default::default()
            }),
        )
    };
    let slow = set("first", "Old");
    let current = set("first", "Current");
    current.await.unwrap();
    assert!(slow.await.is_err());
    let cancelled = set("second", "Cancelled");
    discord.remove_plugin_activity("second");
    assert!(cancelled.await.is_err());
    presence_where(server, |p| {
        p["activities"]
            .as_array()
            .is_some_and(|a| a.iter().any(|a| a["name"] == "Current"))
    })
    .await;
    let next = set("second", "Next");
    discord.remove_plugin_activity("first");
    next.await.unwrap();
    presence_where(server, |p| {
        p["activities"]
            .as_array()
            .is_some_and(|a| a.iter().any(|a| a["name"] == "Next"))
    })
    .await;
    discord.remove_plugin_activity("second");
    presence_where(server, |p| {
        p["activities"]
            .as_array()
            .is_some_and(|a| a.iter().all(|a| a["name"] != "Next"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts testing/fake_discord.ts with bun; run scripts/test-fake-discord"]
async fn shows_status_and_games() {
    let Fixture {
        _fake,
        discord,
        server,
        ..
    } = Fixture::start_with_games("shows_status_and_games").await;
    // Alice's custom status from her settings shows from this session, and
    // changing it changes what the session shows.
    let custom = snapshot_where(&discord, |snapshot| snapshot.custom_status.is_some())
        .await
        .custom_status
        .clone()
        .unwrap();
    assert_eq!(
        (custom.text.as_str(), custom.emoji_name.as_deref()),
        ("Testing Icebreak", Some("🧪"))
    );
    presence_where(server, |presence| {
        presence["activities"][0]["state"] == "Testing Icebreak"
    })
    .await;
    #[cfg(target_os = "linux")]
    if let Some(directory) = std::env::var_os("ICEBREAK_DISCORD_RPC_DIR") {
        plays_through_rpc(&discord, server, std::path::Path::new(&directory)).await;
    }
    let away = CustomStatus {
        text: "Fixing the bridge".into(),
        emoji_name: Some("🔧".into()),
        ..Default::default()
    };
    discord.set_custom_status(Some(away.clone())).await.unwrap();
    snapshot_where(&discord, |snapshot| {
        snapshot.custom_status.as_ref() == Some(&away)
    })
    .await;
    presence_where(server, |presence| {
        presence["activities"][0]["emoji"]["name"] == "🔧"
    })
    .await;
    discord.set_custom_status(None).await.unwrap();
    snapshot_where(&discord, |snapshot| snapshot.custom_status.is_none()).await;
    presence_where(server, |presence| {
        presence["activities"] == serde_json::json!([])
    })
    .await;
    // So does the status.
    discord.set_status("dnd").await.unwrap();
    snapshot_where(&discord, |snapshot| snapshot.presence == "dnd").await;
    presence_where(server, |presence| presence["status"] == "dnd").await;
    discord.set_status("online").await.unwrap();
    presence_where(server, |presence| presence["status"] == "online").await;
}

/// What Alice's settings on the fake say of her status.
fn status_settings(server: &str) -> settings::StatusSettings {
    let answer: serde_json::Value =
        serde_json::from_str(&control(server, "GET", "/_control/settings", "")).unwrap();
    settings::read(answer["settings"].as_str().unwrap())
}
