//! The voice calls' live tests, which need `scripts/test-stack up` or the voice harness.

use super::*;
use crate::{session::Session, test_support::Controller};
use tokio::time::Instant;

async fn wait(controller: &mut Controller, matches: impl Fn(&State) -> bool) -> State {
    tokio::time::timeout(Duration::from_secs(25), async {
        loop {
            let state = controller.states.borrow_and_update().clone();
            if matches(&state) {
                return state;
            }
            assert!(state.error.is_none(), "voice error: {:?}", state.error);
            controller
                .states
                .changed()
                .await
                .expect("voice worker stopped");
        }
    })
    .await
    .expect("voice state deadline exceeded")
}

async fn output_energy() -> f64 {
    let output = tokio::task::spawn_blocking(|| {
        std::process::Command::new("timeout")
            .args([
                "3s",
                "parec",
                "--device=icebreak_test_output.monitor",
                "--format=s16le",
                "--rate=48000",
                "--channels=1",
                "--latency-msec=50",
            ])
            .output()
            .expect("parec must be available")
    })
    .await
    .unwrap();
    let samples: Vec<_> = output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f64)
        .collect();
    assert!(
        samples.len() > 48_000,
        "virtual speaker monitor produced too few samples"
    );
    let (real, imaginary) =
        samples
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(real, imaginary), (i, value)| {
                let phase = std::f64::consts::TAU * 440.0 * i as f64 / 48_000.0;
                (real + value * phase.cos(), imaginary + value * phase.sin())
            });
    real.hypot(imaginary) * 2.0 / samples.len() as f64
}

/// Measures until `enough` holds, for up to `within`, and returns the last
/// measurement: audio that takes a while to start, on a cold SFU or a busy
/// machine, is waited for rather than failing the check.
async fn energy_until(enough: impl Fn(f64) -> bool, within: Duration) -> f64 {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let energy = output_energy().await;
        if enough(energy) || tokio::time::Instant::now() >= deadline {
            return energy;
        }
    }
}

async fn virtual_devices(controller: &mut Controller) {
    let state = controller.states.borrow().clone();
    let microphone = state
        .microphones
        .iter()
        .find(|device| device.name.contains("Icebreak_test_microphone"))
        .expect("run scripts/test-voice to create the virtual microphone")
        .id
        .clone();
    let speaker = state
        .speakers
        .iter()
        .find(|device| device.name.contains("Icebreak_test_speakers"))
        .expect("run scripts/test-voice to create virtual speakers")
        .id
        .clone();
    controller.command(Command::Microphone(microphone.clone()));
    controller.command(Command::Speaker(speaker.clone()));
    wait(controller, |state| {
        state.microphone.as_ref() == Some(&microphone) && state.speaker.as_ref() == Some(&speaker)
    })
    .await;
}

struct ReceiverProcess(std::process::Child);

impl Drop for ReceiverProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn receiver_ack(root: &std::path::Path, command: &str) {
    tokio::time::timeout(Duration::from_secs(25), async {
        loop {
            if std::fs::read_to_string(root.join("receiver-ack"))
                .ok()
                .as_deref()
                == Some(command)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("receiver did not acknowledge command");
}

async fn receiver_command(root: &std::path::Path, command: &str) {
    std::fs::write(root.join("receiver-command"), command).unwrap();
    receiver_ack(root, command).await;
}

#[test]
#[ignore = "child process of the slow-authorization cancellation test"]
fn cancel_pending_join() {
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("test harness only"),
    );
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let bob = Session::restore(root.join("bob")).await.unwrap();
        let sync = bob.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let mut controller = Controller::start(bob.lease()).unwrap();
        controller.command(Command::Join(manifest["voice"].as_str().unwrap().into()));
        wait(&mut controller, |state| state.phase == Phase::Joining).await;
        tokio::time::timeout(Duration::from_secs(25), async {
            while std::fs::read_to_string(root.join("receiver-command"))
                .ok()
                .as_deref()
                != Some("cancel")
            {
                assert_eq!(controller.states.borrow().phase, Phase::Joining);
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .unwrap();
        let start = Instant::now();
        controller.command(Command::Leave);
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let state = controller.states.borrow_and_update().clone();
                assert_ne!(
                    state.phase,
                    Phase::Connected,
                    "cancelled join became connected"
                );
                assert!(
                    state.error.is_none(),
                    "cancellation error: {:?}",
                    state.error
                );
                if state.phase == Phase::Disconnected {
                    break;
                }
                controller.states.changed().await.unwrap();
            }
        })
        .await
        .expect("Leave waited for stalled authorization");
        std::fs::write(
            root.join("cancel-milliseconds"),
            start.elapsed().as_millis().to_string(),
        )
        .unwrap();
        controller.stop().await;
        sync.stop().await;
        std::fs::write(root.join("receiver-ack"), "cancel").unwrap();
    });
}

#[test]
#[ignore = "child process of the virtual-device integration test"]
fn native_receiver() {
    a_tone_opens_the_gate();
    let root = std::path::PathBuf::from(
        std::env::var("ICEBREAK_TEST_VOICE_ROOT").expect("test harness only"),
    );
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let bob = Session::restore(root.join("bob")).await.unwrap();
        let sync = bob.start_sync().await.unwrap();
        sync.wait_until_ready().await.unwrap();
        let mut controller = Controller::start(bob.lease()).unwrap();
        controller.command(Command::Join(manifest["voice"].as_str().unwrap().into()));
        let state = wait(&mut controller, |state| {
            state.phase == Phase::Connected && state.participants.len() == 2
        })
        .await;
        assert!(state.muted);
        virtual_devices(&mut controller).await;
        std::fs::write(root.join("receiver-ack"), "ready").unwrap();
        let mut previous = String::new();
        tokio::time::timeout(Duration::from_secs(90), async {
            loop {
                let command =
                    std::fs::read_to_string(root.join("receiver-command")).unwrap_or_default();
                if command != previous {
                    match command.as_str() {
                        "deafen" => {
                            controller.command(Command::Deafen(true));
                            wait(&mut controller, |state| state.deafened && state.muted).await;
                        }
                        "undeafen" => {
                            controller.command(Command::Deafen(false));
                            let state = wait(&mut controller, |state| !state.deafened).await;
                            assert!(state.muted);
                        }
                        "unmute" => {
                            controller.command(Command::Mute(false));
                            wait(&mut controller, |state| !state.muted).await;
                        }
                        "mute" => {
                            controller.command(Command::Mute(true));
                            wait(&mut controller, |state| state.muted).await;
                        }
                        "leave" => {
                            controller.command(Command::Leave);
                            wait(&mut controller, |state| state.phase == Phase::Disconnected).await;
                            std::fs::write(root.join("receiver-ack"), "leave").unwrap();
                            break;
                        }
                        "" => {}
                        _ => panic!("unknown receiver command"),
                    }
                    if !command.is_empty() {
                        std::fs::write(root.join("receiver-ack"), &command).unwrap();
                    }
                    previous = command;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("receiver harness deadline exceeded");
        controller.stop().await;
        sync.stop().await;
    });
}

#[test]
fn join_errors_keep_the_cause_users_can_act_on() {
    let missing = join_error(matrix_rtc_livekit::CallError::Signalling(
        "the homeserver advertises no livekit transport and no fallback URL is configured".into(),
    ));
    assert!(missing.to_string().contains("MSC4143"));
    let refused = join_error(matrix_rtc_livekit::CallError::Media(
        matrix_rtc_media::TransportError::Connect("401 from the token service".into()),
    ));
    assert!(refused.to_string().contains("refused"));
    assert!(!refused.to_string().contains("401"));
}

#[test]
#[ignore = "requires scripts/test-voice and scripts/test-stack up; uses virtual audio only"]
fn persistent_encrypted_voice_and_native_audio() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    a_tone_opens_the_gate();
    let runtime = icebreak_protocol::runtime::BackgroundRuntime::new().unwrap();
    runtime.block_on(async {
        let root = crate::voice_demo::provision().await.unwrap();
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("rooms.json")).unwrap()).unwrap();
        let voice_id = manifest["voice"].as_str().unwrap().to_string();
        let text_id = manifest["text"].as_str().unwrap();
        let alice = Session::restore(root.join("alice")).await.unwrap();
        assert!(
            require_voice_channel(
                &alice
                    .client
                    .get_room(&OwnedRoomId::try_from(text_id).unwrap())
                    .unwrap()
            )
            .await
            .is_err()
        );
        let mut plain = matrix_sdk::ruma::api::client::room::create_room::v3::Request::new();
        plain.creation_content = Some(
            matrix_sdk::ruma::serde::Raw::from_json_string(
                serde_json::json!({"type":"org.matrix.msc3417.call"}).to_string(),
            )
            .unwrap(),
        );
        let plain = alice.client.create_room(plain).await.unwrap();
        assert!(require_voice_channel(&plain).await.is_err());
        // Even an encrypted room must have an encrypted RTC slot.
        let voice_room = alice
            .client
            .get_room(&OwnedRoomId::try_from(voice_id.clone()).unwrap())
            .unwrap();
        matrix_rtc_livekit::open_slot(&alice.client, &voice_id, "m.call#ROOM", "m.call", None)
            .await
            .unwrap();
        assert!(require_voice_channel(&voice_room).await.is_err());
        matrix_rtc_livekit::open_slot(
            &alice.client,
            &voice_id,
            "m.call#ROOM",
            "m.call",
            Some(matrix_rtc_core::SlotEncryption {
                encryption_type: "m.per_member".into(),
                extra: Default::default(),
            }),
        )
        .await
        .unwrap();
        let alice_sync = alice.start_sync().await.unwrap();
        alice_sync.wait_until_ready().await.unwrap();
        let mut first = Controller::start(alice.lease()).unwrap();
        first.command(Command::Join(voice_id.clone()));
        let state = wait(&mut first, |state| {
            state.phase == Phase::Connected && state.participants.len() == 1
        })
        .await;
        assert!(state.muted);
        virtual_devices(&mut first).await;
        // Hold authorization open after Bob publishes membership. Leave
        // must cancel that request and remove Bob before a fresh join.
        let stalled = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", stalled.local_addr().unwrap());
        let mut cancelling = ReceiverProcess(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "voice::tests::cancel_pending_join", "--ignored", "--nocapture"])
            .env("ICEBREAK_TEST_VOICE_ROOT", &root).env("ICEBREAK_RTC_AUTHORIZATION_URL", url).spawn().unwrap());
        let (pending_request, _) = tokio::time::timeout(Duration::from_secs(25), stalled.accept()).await.unwrap().unwrap();
        wait(&mut first, |state| state.participants.len() == 2).await;
        receiver_command(&root, "cancel").await;
        assert!(cancelling.0.wait().unwrap().success());
        wait(&mut first, |state| state.participants.len() == 1).await;
        drop(pending_request);
        let cancel_milliseconds: u64 = std::fs::read_to_string(root.join("cancel-milliseconds")).unwrap().parse().unwrap();
        std::fs::remove_file(root.join("receiver-command")).unwrap();
        std::fs::remove_file(root.join("receiver-ack")).unwrap();
        // Longer than a heartbeat; there is no timeout based on being alone.
        let wait_alone = if std::env::var("ICEBREAK_TEST_FAST").as_deref() == Ok("1") { 1 } else { 30 };
        tokio::time::sleep(Duration::from_secs(wait_alone)).await;
        assert_eq!(first.states.borrow().phase, Phase::Connected);
        assert_eq!(first.states.borrow().participants.len(), 1);
        // Each client needs its own process: LiveKit shares an ADM within
        // one process, unlike two friends running Icebreak on separate machines.
        let mut receiver = ReceiverProcess(std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "voice::tests::native_receiver", "--ignored", "--nocapture"])
            .env("ICEBREAK_TEST_VOICE_ROOT", &root).spawn().unwrap());
        receiver_ack(&root, "ready").await;
        wait(&mut first, |state| state.participants.len() == 2).await;
        first.command(Command::Mute(false));
        wait(&mut first, |state| !state.muted).await;
        // The first audio may take a few seconds to get through; the
        // reference is a whole window once it does.
        energy_until(|energy| energy > 50.0, Duration::from_secs(20)).await;
        let signal = output_energy().await;
        assert!(
            signal > 50.0,
            "native encrypted microphone did not reach virtual speakers: {signal}"
        );
        #[cfg(all(feature = "matrix-rust-webrtc", not(feature = "matrix-libwebrtc")))]
        {
            // The whole chain runs: DeepFilterNet takes the steady tone out
            // as noise and hears no speech in it, so the gate shuts.
            icebreak_audio::noise::set(icebreak_audio::noise::Suppressor::DeepFilterNet);
            let suppressed =
                energy_until(|energy| energy < signal * 0.05, Duration::from_secs(10)).await;
            assert!(
                suppressed < signal * 0.05,
                "DeepFilterNet and the gate let the tone through: {suppressed} vs {signal}"
            );
            // The gain control and leveling, which raised the silence, take
            // a moment to bring the tone back down.
            a_tone_opens_the_gate();
            let reopened =
                energy_until(|energy| energy > signal * 0.25, Duration::from_secs(10)).await;
            assert!(
                reopened > signal * 0.25,
                "the gate didn't open again: {reopened} vs {signal}"
            );
            // The stereo setting publishes the microphone again as stereo
            // Opus, and turning it off as mono: the tone gets through both.
            for stereo in [true, false] {
                use icebreak_audio::voice_modules;
                voice_modules::set(voice_modules::Modules {
                    stereo,
                    ..voice_modules::get()
                });
                // Past the microphone opening again and the new track.
                tokio::time::sleep(Duration::from_secs(2)).await;
                let heard =
                    energy_until(|energy| energy > signal * 0.25, Duration::from_secs(10)).await;
                assert!(
                    heard > signal * 0.25,
                    "the tone didn't get through with stereo {stereo}: {heard} vs {signal}"
                );
            }
        }
        receiver_command(&root, "deafen").await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let deafened = output_energy().await;
        assert!(
            deafened < signal * 0.05,
            "deafen did not silence output: {deafened} vs {signal}"
        );
        receiver_command(&root, "undeafen").await;
        assert!(output_energy().await > signal * 0.25);
        // In push to talk the microphone is silent until the key is held.
        icebreak_audio::push_to_talk::set_on(true);
        tokio::time::sleep(Duration::from_secs(1)).await;
        let key_up = output_energy().await;
        assert!(
            key_up < signal * 0.05,
            "push to talk sent with the key up: {key_up} vs {signal}"
        );
        icebreak_audio::push_to_talk::hold(true);
        tokio::time::sleep(Duration::from_secs(1)).await;
        let key_held = output_energy().await;
        assert!(
            key_held > signal * 0.25,
            "push to talk didn't send with the key held: {key_held} vs {signal}"
        );
        icebreak_audio::push_to_talk::hold(false);
        icebreak_audio::push_to_talk::set_on(false);
        first.command(Command::Mute(true));
        wait(&mut first, |state| state.muted).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(
            output_energy().await < signal * 0.05,
            "mute did not silence captured audio"
        );
        receiver_command(&root, "unmute").await;
        let reverse = output_energy().await;
        assert!(reverse > 50.0, "reverse native audio did not reach speakers: {reverse}");
        receiver_command(&root, "mute").await;
        receiver_command(&root, "leave").await;
        assert!(receiver.0.wait().unwrap().success());
        wait(&mut first, |state| state.participants.len() == 1).await;
        assert_eq!(first.states.borrow().phase, Phase::Connected);
        first.command(Command::Leave);
        wait(&mut first, |state| state.phase == Phase::Disconnected).await;
        first.stop().await;
        alice_sync.stop().await;
        std::fs::write(
            root.join("voice-result.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "virtual_devices":true, "physical_hardware":false, "wait_alone_seconds":wait_alone,
                "cancel_stalled_join_milliseconds":cancel_milliseconds, "cancelled_membership_removed":true,
                "joined_muted":true, "late_join":true, "native_encrypted_audio":true,
                "received_440hz_amplitude":signal, "reverse_440hz_amplitude":reverse, "deafened_amplitude":deafened,
                "push_to_talk_key_up_amplitude":key_up, "push_to_talk_key_held_amplitude":key_held,
                "mute":true, "deafen":true, "clean_leave":true
            }))
            .unwrap(),
        )
        .unwrap();
        println!(
            "Voice controller and native virtual-device audio passed; report {}",
            root.join("voice-result.json").display()
        );
    });
}

mod participants;
#[cfg(all(feature = "matrix-rust-webrtc", not(feature = "matrix-libwebrtc")))]
mod sending;
mod stress;
#[cfg(all(feature = "matrix-rust-webrtc", not(feature = "matrix-libwebrtc")))]
mod video;

/// A tone isn't speech, but it's loud enough to open the gate with the
/// suppressor off, which would take a steady tone out. On the pure-Rust
/// engine the microphone runs Discord's chain; libwebrtc doesn't read it.
fn a_tone_opens_the_gate() {
    icebreak_audio::noise::set(icebreak_audio::noise::Suppressor::Off);
}
