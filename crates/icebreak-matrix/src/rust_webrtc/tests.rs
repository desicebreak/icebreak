//! Live: two disposable accounts on the local stack (`scripts/test-stack
//! up`) get SFU tokens from the authorisation service and talk through
//! [`RustLiveKitTransport`], as a `CallEngine` would drive it, with media
//! encrypted under per-participant keys as MSC4195 has it.
//!
//! ```sh
//! cargo test --profile fast -p icebreak-matrix --features matrix-rust-webrtc \
//!   rust_webrtc -- --ignored --nocapture
//! ```

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use icebreak_livekit::{ConnectOptions, KeyRing, Room, TokenSource};
use matrix_rtc_livekit::identity::pseudonymous_identity;
use matrix_rtc_media::{
    AudioFrame, ConnectionContext, ConnectionEvent, MediaStreamKind, MediaTransport,
    OwnMemberClaims, PublishOptions, TransportConnection,
};
use matrix_sdk::Client;
use tokio::sync::mpsc::UnboundedReceiver;

use super::RustLiveKitTransport;
use crate::live_fixtures::{HOMESERVER, PASSWORD, register};

/// The test stack's authorisation service, the `livekit_service_url` a focus
/// would announce.
const SERVICE: &str = "http://localhost:16080";
const RATE: u32 = 48_000;
const TONE: f32 = 440.0;

struct Member {
    claims: OwnMemberClaims,
    connection: Box<dyn TransportConnection>,
    events: UnboundedReceiver<ConnectionEvent>,
}

/// A new account, signed in, and the membership claims it joins with.
async fn account() -> (Client, OwnMemberClaims) {
    let account = register().await;
    let client = Client::builder()
        .homeserver_url(HOMESERVER)
        .build()
        .await
        .unwrap();
    client
        .matrix_auth()
        .login_username(&account, PASSWORD)
        .send()
        .await
        .unwrap();
    let claims = OwnMemberClaims {
        member_id: uuid::Uuid::new_v4().simple().to_string(),
        user_id: client.user_id().unwrap().to_string(),
        device_id: client.device_id().unwrap().to_string(),
    };
    (client, claims)
}

fn context(room_id: &str, claims: &OwnMemberClaims) -> ConnectionContext {
    ConnectionContext {
        room_id: room_id.to_owned(),
        slot_id: "m.call#ROOM".to_owned(),
        member: claims.clone(),
    }
}

async fn join(room_id: &str, keys: Arc<KeyRing>) -> Member {
    let (client, claims) = account().await;
    let transport = RustLiveKitTransport::new(reqwest::Client::new(), Arc::new(client))
        .with_options(ConnectOptions {
            encryption: Some(keys),
            ..ConnectOptions::default()
        });
    let context = context(room_id, &claims);
    let (connection, events) = transport.connect(SERVICE, &context).await.unwrap();
    Member {
        claims,
        connection,
        events,
    }
}

/// The power of `frequency` against the signal's whole energy, 0 to 1.
fn share(samples: &[i16], frequency: f32) -> f64 {
    let coefficient = 2.0 * (std::f64::consts::TAU * f64::from(frequency) / f64::from(RATE)).cos();
    let (mut previous, mut before) = (0.0, 0.0);
    for &sample in samples {
        let current = f64::from(sample) + coefficient * previous - before;
        before = previous;
        previous = current;
    }
    let power = previous * previous + before * before - coefficient * previous * before;
    let energy: f64 = samples.iter().map(|&s| f64::from(s).powi(2)).sum();
    2.0 * power / (energy * samples.len() as f64).max(1.0)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn rust_transport_carries_audio_between_members() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    crate::test_support::logging();
    let room_id = format!("!rust-webrtc-{}:synapse", uuid::Uuid::new_v4().simple());
    let (alice_keys, bob_keys) = (Arc::new(KeyRing::default()), Arc::new(KeyRing::default()));
    let alice = join(&room_id, Arc::clone(&alice_keys)).await;
    let mut bob = join(&room_id, Arc::clone(&bob_keys)).await;
    let alice_identity = pseudonymous_identity(
        &alice.claims.user_id,
        &alice.claims.device_id,
        &alice.claims.member_id,
    );
    // Alice's key, as her `m.rtc.encryption_keys` would hand it to Bob.
    let alice_key = uuid::Uuid::new_v4().into_bytes();
    alice_keys.set_key(&alice_identity, 0, &alice_key);
    bob_keys.set_key(&alice_identity, 0, &alice_key);

    let microphone = alice
        .connection
        .publish(PublishOptions::microphone())
        .await
        .unwrap();
    let sender = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for chunk in 0u64.. {
            tick.tick().await;
            let data = (0..480u64)
                .map(|i| {
                    let t = (chunk * 480 + i) as f32 / RATE as f32;
                    ((t * TONE * std::f32::consts::TAU).sin() * 10_000.0) as i16
                })
                .collect();
            let frame = AudioFrame {
                data,
                sample_rate: RATE,
                num_channels: 1,
                samples_per_channel: 480,
            };
            if microphone.capture_audio(frame).await.is_err() {
                break;
            }
        }
    });

    let heard = tokio::time::timeout(Duration::from_secs(20), async {
        let track = loop {
            match bob.events.recv().await.expect("Bob's connection events") {
                ConnectionEvent::TrackAdded {
                    identity,
                    kind: MediaStreamKind::Microphone,
                    track,
                } => {
                    // The identity the SFU gives Alice is the one the
                    // transport derives from her membership.
                    assert_eq!(identity, alice_identity);
                    break track;
                }
                other => println!("Bob: {other:?}"),
            }
        };
        let mut frames = track.audio_frames().expect("an audio track");
        let mut heard = Vec::new();
        while heard.len() < RATE as usize * 2 {
            heard.extend(frames.next().await.expect("audio frames").data);
        }
        let stats = track.receive_stats().await.unwrap_or_default();
        println!("Bob: {} packets received", stats.packets_received);
        heard.split_off(RATE as usize / 2)
    })
    .await
    .expect("Bob hears Alice within 20 s");

    let tone = share(&heard, TONE);
    println!(
        "Bob: {} samples, {:.1}% of the energy at {TONE} Hz",
        heard.len(),
        tone * 100.0
    );
    assert!(tone > 0.9, "Bob didn't hear Alice's tone");

    sender.abort();
    alice.connection.close().await.unwrap();
    bob.connection.close().await.unwrap();
}

/// Rejoining after a failed resume asks the authorisation service again:
/// the token it gets joins the same room as the same participant.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack: scripts/test-stack up"]
async fn rejoining_gets_a_token_for_the_same_participant() {
    let room_id = format!(
        "!rust-webrtc-rejoin-{}:synapse",
        uuid::Uuid::new_v4().simple()
    );
    let (client, claims) = account().await;
    let transport = RustLiveKitTransport::new(reqwest::Client::new(), Arc::new(client));
    let tokens = transport.tokens(SERVICE, &context(&room_id, &claims));
    let first = tokens.fetch().await.unwrap();
    let again = tokens.token().await.unwrap();
    let (room, _events) = Room::connect(&first.url, &again, ConnectOptions::default())
        .await
        .expect("the new token joins");
    assert_eq!(
        room.local_identity(),
        pseudonymous_identity(&claims.user_id, &claims.device_id, &claims.member_id)
    );
    room.close().await;
}
