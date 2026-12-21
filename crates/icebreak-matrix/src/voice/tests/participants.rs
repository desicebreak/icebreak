//! Headless participants, scripted, unverified and many at once.
use super::*;

/// One participant process for `testing/test_voice_reliability.py`. Reads
/// commands appended to `<name>.commands` and rewrites `<name>.state.json`
/// after every voice change, so the harness can kill, pause or isolate it.
#[test]
#[ignore = "child process of testing/test_voice_reliability.py"]
fn scripted_participant() {
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("test harness only"),
    );
    let name = std::env::var("ICEBREAK_TEST_PARTICIPANT").expect("test harness only");
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // Disposable fixture accounts only: dependency diagnostics are opt-in.
    match std::env::var("ICEBREAK_TEST_LOG") {
        Ok(filter) => tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::new(filter))
            .init(),
        Err(_) => crate::test_support::logging(),
    }
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let voice_id = manifest["voice"].as_str().unwrap().to_string();
        let session = match std::env::var("ICEBREAK_TEST_LOGIN") {
            // "<homeserver> <user>": a new device of an existing fixture account.
            Ok(login) if !root.join(&name).join("active.toml").exists() => {
                let (homeserver, user) = login.split_once(' ').unwrap();
                Session::login(root.join(&name), homeserver, user, "talk-test-only").await.unwrap()
            }
            _ => Session::restore(root.join(&name)).await.unwrap(),
        };
        let sync = session.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let mut controller = Controller::start(session.lease()).unwrap();
        let started = Instant::now();
        let state_path = root.join(format!("{name}.state.json"));
        let write_state = |state: &State, sequence: u64| {
            let snapshot = serde_json::json!({
                "sequence": sequence,
                "seconds": started.elapsed().as_secs_f64(),
                "phase": format!("{:?}", state.phase),
                "participants": state.participants.iter().map(|person| &person.user).collect::<Vec<_>>(),
                "people": state.participants.iter().map(|person| serde_json::json!({
                    "user": person.user, "connected": person.connected, "problem": person.problem,
                })).collect::<Vec<_>>(),
                "members": state.participants.iter().map(|person| &person.id).collect::<Vec<_>>(),
                "muted": state.muted,
                "error": state.error,
                "warning": state.warning,
            });
            let temporary = state_path.with_extension("tmp");
            std::fs::write(&temporary, serde_json::to_vec(&snapshot).unwrap()).unwrap();
            std::fs::rename(&temporary, &state_path).unwrap();
        };
        let mut sequence = 0;
        write_state(&controller.states.borrow_and_update().clone(), sequence);
        let commands_path = root.join(format!("{name}.commands"));
        let mut handled = 0;
        let mut poll = tokio::time::interval(Duration::from_millis(100));
        'run: loop {
            tokio::select! {
                changed = controller.states.changed() => {
                    if changed.is_err() { break; }
                    sequence += 1;
                    write_state(&controller.states.borrow_and_update().clone(), sequence);
                }
                _ = poll.tick() => {
                    let commands = std::fs::read_to_string(&commands_path).unwrap_or_default();
                    let lines: Vec<_> = commands.lines().collect();
                    for command in &lines[handled.min(lines.len())..] {
                        match *command {
                            "join" => { controller.command(Command::Join(voice_id.clone())); }
                            "leave" => { controller.command(Command::Leave); }
                            "unmute" => { controller.command(Command::Mute(false)); }
                            "mute" => { controller.command(Command::Mute(true)); }
                            "leave-stale" => { controller.command(Command::LeaveStale); }
                            "exit" => break 'run,
                            other => panic!("unknown participant command {other}"),
                        }
                    }
                    handled = lines.len();
                }
            }
        }
        controller.stop().await;
        sync.stop().await;
    });
}

/// Joins with a new, unverified device of a fixture account, as a client
/// with a looser key policy could. Icebreak's own identity-based policy
/// refuses to send anything from an unverified device.
#[test]
#[ignore = "child process of testing/test_voice_reliability.py"]
fn unverified_participant() {
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("test harness only"),
    );
    let user = std::env::var("ICEBREAK_TEST_LOGIN_USER").expect("test harness only");
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(tokio::task::LocalSet::new().run_until(async move {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let voice_id = OwnedRoomId::try_from(manifest["voice"].as_str().unwrap()).unwrap();
        let client = Client::builder()
            .homeserver_url("http://localhost:18008")
            .sqlite_store(root.join("unverified"), None)
            .with_room_key_recipient_strategy(matrix_sdk_crypto::CollectStrategy::AllDevices)
            .build()
            .await
            .unwrap();
        client
            .matrix_auth()
            .login_username(&user, "talk-test-only")
            .send()
            .await
            .unwrap();
        let sync = matrix_sdk_ui::sync_service::SyncService::builder(client.clone())
            .build()
            .await
            .unwrap();
        sync.start().await;
        let room = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if let Some(room) = client.get_room(&voice_id)
                    && room.state() == matrix_sdk::RoomState::Joined
                {
                    return room;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await
        .unwrap();
        let call = Call::join(
            &room,
            CallOptions {
                livekit_service_url_fallback: Some("http://localhost:16080".into()),
                sticky_duration_ms: Some(STICKY_DURATION_MS),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let commands = root.join("unverified.commands");
        let state = root.join("unverified.state.json");
        std::fs::write(
            &state,
            serde_json::json!({"phase":"Connected","member":call.membership_id()}).to_string(),
        )
        .unwrap();
        while !std::fs::read_to_string(&commands)
            .unwrap_or_default()
            .contains("exit")
        {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tokio::time::timeout(Duration::from_secs(10), call.leave())
            .await
            .unwrap()
            .unwrap();
        std::fs::write(&state, r#"{"phase":"Disconnected"}"#).unwrap();
        sync.stop().await;
    }));
}

/// Remote load for `testing/measure_connected.py` and `testing/stress_voice.py`:
/// Bob plus extra fixture accounts in one process. Generated tones use no audio
/// device, so one process can publish for every account. Commands appended to
/// `load.commands`: `chat-start`, `chat-stop`, `say TEXT`, `join N`, `leave`,
/// `exit`, `dtx on|off` (for later joins), `pattern all|conversation` and
/// `camera N`, which films the first N joined accounts with the test
/// pattern (`ICEBREAK_CAMERA_TEST_PATTERN=1`), and mutes the rest.
/// `conversation` passes the tone around, one speaker for 3 s at a time, with
/// digital silence from everyone else. `ICEBREAK_TEST_PUBLISH_ONLY=1` stops the load
/// accounts subscribing, so this process does not decode every stream.
#[test]
#[ignore = "child process of testing/measure_connected.py"]
fn load_participants() {
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("test harness only"),
    );
    let extra: usize =
        std::env::var("ICEBREAK_TEST_EXTRA_ACCOUNTS").map_or(0, |count| count.parse().unwrap());
    let publish_only = std::env::var("ICEBREAK_TEST_PUBLISH_ONLY").is_ok_and(|value| value == "1");
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(tokio::task::LocalSet::new().run_until(async move {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let voice_id = OwnedRoomId::try_from(manifest["voice"].as_str().unwrap()).unwrap();
        let text_id = OwnedRoomId::try_from(manifest["text"].as_str().unwrap()).unwrap();
        let status = |text: &str| std::fs::write(root.join("load.status"), text).unwrap();
        let bob = Session::restore(root.join("bob")).await.unwrap();
        let mut sessions = vec![bob];
        for index in 0..extra {
            let directory = root.join(format!("load-{index}"));
            let session = if directory.join("active.toml").exists() {
                Session::restore(directory).await.unwrap()
            } else {
                let username = format!("icebreak_load_{}_{index}", uuid::Uuid::new_v4().simple());
                let mut request = matrix_sdk::ruma::api::client::account::register::v3::Request::new();
                request.username = Some(username.clone());
                request.password = Some("talk-test-only".into());
                request.inhibit_login = true;
                request.auth = Some(matrix_sdk::ruma::api::client::uiaa::AuthData::Dummy(Default::default()));
                sessions[0].client.send(request).await.unwrap();
                let session = Session::login(directory, "http://localhost:18008", &username, "talk-test-only").await.unwrap();
                let user = session.client.user_id().unwrap().to_owned();
                sessions[0].client.get_room(&voice_id).unwrap().invite_user_by_id(&user).await.unwrap();
                session.client.join_room_by_id(&voice_id).await.unwrap();
                session
            };
            sessions.push(session);
        }
        let mut syncs = Vec::new();
        for session in &sessions {
            let sync = session.start_sync().await.unwrap();
            sync.wait_until_ready().await.unwrap();
            syncs.push(sync);
        }
        status("ready");
        let commands = root.join("load.commands");
        let mut handled = 0;
        let mut calls = Vec::new();
        let mut tones = Vec::new();
        let mut cameras: Vec<crate::video::Filming> = Vec::new();
        let mut chatting = false;
        let mut dtx = true;
        let conversation = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let speakers = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let started = std::time::Instant::now();
        let mut sent = 0u64;
        let mut chat = tokio::time::interval(Duration::from_secs(2));
        'run: loop {
            tokio::select! {
                _ = chat.tick(), if chatting => {
                    sent += 1;
                    let room = sessions[0].client.get_room(&text_id).unwrap();
                    let body = format!("Load message {sent}: the quick brown fox jumps over the lazy dog.");
                    let _ = room.send(matrix_sdk::ruma::events::room::message::RoomMessageEventContent::text_plain(body)).await;
                }
                _ = tokio::time::sleep(Duration::from_millis(200)) => {
                    let text = std::fs::read_to_string(&commands).unwrap_or_default();
                    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
                    for command in lines.iter().skip(handled) {
                        match command.split_once(' ').unwrap_or((command, "")) {
                            ("chat-start", _) => chatting = true,
                            ("chat-stop", _) => chatting = false,
                            ("dtx", value) => dtx = value == "on",
                            ("pattern", value) => conversation.store(value == "conversation", std::sync::atomic::Ordering::Relaxed),
                            ("say", text) => {
                                let room = sessions[0].client.get_room(&text_id).unwrap();
                                let _ = room.send(matrix_sdk::ruma::events::room::message::RoomMessageEventContent::text_plain(text)).await;
                            }
                            ("join", count) => {
                                let count: usize = count.parse().unwrap();
                                for (index, session) in sessions.iter().enumerate().skip(calls.len()).take(count.saturating_sub(calls.len())) {
                                    let room = session.client.get_room(&voice_id).unwrap();
                                    let call = Call::join(&room, CallOptions {
                                        livekit_service_url_fallback: Some("http://localhost:16080".into()),
                                        sticky_duration_ms: Some(STICKY_DURATION_MS),
                                        auto_subscribe: !publish_only,
                                        ..Default::default()
                                    }).await.unwrap();
                                    let (pattern, count) = (conversation.clone(), speakers.clone());
                                    let speaking = move || {
                                        use std::sync::atomic::Ordering::Relaxed;
                                        !pattern.load(Relaxed)
                                            || (started.elapsed().as_secs() / 3) as usize % count.load(Relaxed).max(1) == index
                                    };
                                    // Distinct tones keep every stream audible and decodable.
                                    tones.push(crate::calls::publish_tone_while(&call, 300.0 + 60.0 * index as f64, dtx, speaking).await.unwrap());
                                    calls.push(call);
                                    speakers.store(calls.len(), std::sync::atomic::Ordering::Relaxed);
                                }
                                status(&format!("joined {}", calls.len()));
                            }
                            ("camera", count) => {
                                let count: usize = count.parse().unwrap();
                                for (index, camera) in cameras.iter_mut().enumerate() {
                                    if index >= count && camera.filming() {
                                        camera.pause();
                                    } else if index < count && !camera.filming() {
                                        let opened = camera.open(Some("test-pattern")).await.unwrap();
                                        camera.opened(&calls[index], opened).await.unwrap();
                                    }
                                }
                                while cameras.len() < count.min(calls.len()) {
                                    let mut camera = crate::video::Filming::new().unwrap();
                                    let opened = camera.open(Some("test-pattern")).await.unwrap();
                                    camera.opened(&calls[cameras.len()], opened).await.unwrap();
                                    cameras.push(camera);
                                }
                                let filming = cameras.iter().filter(|camera| camera.filming()).count();
                                status(&format!("filming {filming}"));
                            }
                            ("leave", _) => {
                                cameras.clear();
                                tones.clear();
                                speakers.store(0, std::sync::atomic::Ordering::Relaxed);
                                while let Some(call) = calls.pop() {
                                    let _ = tokio::time::timeout(Duration::from_secs(10), call.leave()).await;
                                }
                                status("ready");
                            }
                            ("exit", _) => break 'run,
                            (other, _) => panic!("unknown load command {other}"),
                        }
                    }
                    handled = lines.len();
                }
            }
        }
        cameras.clear();
        tones.clear();
        while let Some(call) = calls.pop() {
            let _ = tokio::time::timeout(Duration::from_secs(10), call.leave()).await;
        }
        for sync in syncs {
            sync.stop().await;
        }
        status("stopped");
    }));
}
