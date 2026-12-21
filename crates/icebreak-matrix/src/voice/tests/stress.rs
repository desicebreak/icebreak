//! One headless person, driven by a command file.
use super::*;
use livekit::{RoomEvent, prelude::RemoteTrack};

/// One remote participant per process for `testing/join_voice.py`, so each
/// client's cost and key exchange can be measured on its own. It restores the
/// fixture account in `ICEBREAK_TEST_ACCOUNT_DIR` and reads `join`, `leave` and
/// `exit` from `commands` there. While joined it publishes a tone in turn with
/// the others (`ICEBREAK_TEST_INDEX` of `ICEBREAK_TEST_COUNT`, 3 s each, silence
/// otherwise) and decodes every subscribed audio track, as playback would.
/// `status.json` reports its identity and membership, join and leave times, the
/// remote identities present and those whose key has arrived, the members whose
/// audio currently decrypts, and counts of missing-key and decryption failures.
#[test]
#[ignore = "child process of testing/join_voice.py"]
fn stress_participant() {
    use futures_util::StreamExt;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("test harness only"),
    );
    let account = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_ACCOUNT_DIR").expect("test harness only"),
    );
    let index: usize = std::env::var("ICEBREAK_TEST_INDEX")
        .unwrap()
        .parse()
        .unwrap();
    let count: usize = std::env::var("ICEBREAK_TEST_COUNT")
        .unwrap()
        .parse()
        .unwrap();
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
        let session = Session::restore(account.clone()).await.unwrap();
        let sync = session.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        // Frames that arrived before their key, and frames a held key could not decrypt.
        let missing = std::rc::Rc::new(AtomicUsize::new(0));
        let failures = std::rc::Rc::new(AtomicUsize::new(0));
        let decrypting = std::rc::Rc::new(std::cell::RefCell::new(HashSet::<String>::new()));
        let mut status = serde_json::json!({"phase": "ready"});
        let write = |status: &serde_json::Value| {
            let temporary = account.join("status.json.tmp");
            std::fs::write(&temporary, status.to_string()).unwrap();
            std::fs::rename(temporary, account.join("status.json")).unwrap();
        };
        write(&status);
        let commands = account.join("commands");
        let mut handled = 0;
        let mut call: Option<Call> = None;
        let mut tone = None;
        let mut decoders: Vec<tokio::task::JoinHandle<()>> = Vec::new();
        let started = std::time::Instant::now();
        'run: loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if let Some(active) = call.as_mut() {
                while let Ok(event) = active.events().try_recv() {
                    if let RoomEvent::TrackSubscribed {
                        track: RemoteTrack::Audio(track),
                        ..
                    } = event
                    {
                        let mut stream =
                            livekit::webrtc::audio_stream::native::NativeAudioStream::new(
                                track.rtc_track(),
                                48_000,
                                1,
                            );
                        decoders.push(tokio::spawn(async move {
                            while stream.next().await.is_some() {}
                        }));
                    }
                }
                let present: Vec<String> = active
                    .session()
                    .room()
                    .remote_participants()
                    .keys()
                    .map(ToString::to_string)
                    .collect();
                let keyed: Vec<&String> = present
                    .iter()
                    .filter(|identity| active.imported_key_for(identity))
                    .collect();
                status["present"] = serde_json::json!(present);
                status["keyed"] = serde_json::json!(keyed);
                status["missing_key_events"] = serde_json::json!(missing.load(Ordering::Relaxed));
                status["decryption_failures"] = serde_json::json!(failures.load(Ordering::Relaxed));
                status["decrypting"] =
                    serde_json::json!(decrypting.borrow().iter().collect::<Vec<_>>());
                write(&status);
            }
            let text = std::fs::read_to_string(&commands).unwrap_or_default();
            let lines: Vec<String> = text.lines().map(str::to_owned).collect();
            for command in lines.iter().skip(handled) {
                match command.as_str() {
                    "join" => {
                        let room = session.client.get_room(&voice_id).unwrap();
                        let began = std::time::Instant::now();
                        let joined = Call::join(
                            &room,
                            CallOptions {
                                livekit_service_url_fallback: Some("http://localhost:16080".into()),
                                sticky_duration_ms: Some(STICKY_DURATION_MS),
                                ..Default::default()
                            },
                        )
                        .await
                        .unwrap();
                        status["join_ms"] = serde_json::json!(began.elapsed().as_millis() as u64);
                        status["identity"] = serde_json::json!(joined.local_identity());
                        status["member_id"] = serde_json::json!(joined.membership_id());
                        let mut events = joined.subscribe_call_events();
                        let (missing, counter, decrypting) =
                            (missing.clone(), failures.clone(), decrypting.clone());
                        decoders.push(tokio::task::spawn_local(async move {
                            while let Ok(event) = events.recv().await {
                                if let CallEvent::FrameEncryptionState {
                                    member_id, state, ..
                                } = event
                                {
                                    match state {
                                        matrix_rtc_media::FrameEncryptionState::Ok => {}
                                        matrix_rtc_media::FrameEncryptionState::MissingKey => {
                                            missing.fetch_add(1, Ordering::Relaxed);
                                        }
                                        _ => {
                                            counter.fetch_add(1, Ordering::Relaxed);
                                        }
                                    }
                                    if matches!(state, matrix_rtc_media::FrameEncryptionState::Ok) {
                                        decrypting.borrow_mut().insert(member_id);
                                    } else {
                                        decrypting.borrow_mut().remove(&member_id);
                                    }
                                }
                            }
                        }));
                        let speaking = move || {
                            (started.elapsed().as_secs() / 3) as usize % count.max(1) == index
                        };
                        tone = Some(
                            crate::calls::publish_tone_while(
                                &joined,
                                300.0 + 40.0 * index as f64,
                                true,
                                speaking,
                            )
                            .await
                            .unwrap(),
                        );
                        call = Some(joined);
                        status["phase"] = serde_json::json!("joined");
                    }
                    "leave" => {
                        tone = None;
                        decoders.drain(..).for_each(|task| task.abort());
                        decrypting.borrow_mut().clear();
                        if let Some(active) = call.take() {
                            let began = std::time::Instant::now();
                            let _ =
                                tokio::time::timeout(Duration::from_secs(30), active.leave()).await;
                            status["leave_ms"] =
                                serde_json::json!(began.elapsed().as_millis() as u64);
                        }
                        status["phase"] = serde_json::json!("ready");
                        status["present"] = serde_json::json!([]);
                        status["keyed"] = serde_json::json!([]);
                        status["decrypting"] = serde_json::json!([]);
                        write(&status);
                    }
                    "exit" => break 'run,
                    other => panic!("unknown participant command {other}"),
                }
            }
            handled = lines.len();
        }
        drop(tone);
        if let Some(active) = call.take() {
            let _ = tokio::time::timeout(Duration::from_secs(10), active.leave()).await;
        }
        sync.stop().await;
        status["phase"] = serde_json::json!("stopped");
        write(&status);
    }));
}
