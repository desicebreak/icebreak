//! Live: the pure-Rust engine and the libwebrtc path Icebreak uses today sit
//! in one LiveKit room and hear each other.
//!
//! Needs the local stack (`scripts/test-stack up`), then:
//!
//! ```sh
//! cargo test --profile fast -p icebreak-livekit --test live_libwebrtc -- --ignored --nocapture
//! ```
//!
//! The Rust side publishes a 440 Hz tone, the libwebrtc side 660 Hz, and each
//! must receive the other's tone, not its own and not silence: in the clear;
//! with LiveKit's frame encryption under a shared key, which checks the frame
//! format against libwebrtc's frame cryptor; and with the Rust side limited
//! to ICE over TCP, then to a TURN relay. Two more drop the Rust side's
//! signal connection mid-call, over UDP and over ICE-TCP, and both must
//! hear each other again once the session resumed; another also breaks its
//! publisher's connection beyond an ICE restart, so resuming fails and the
//! Rust side joins the room again and publishes anew. The TURN tests need a
//! TURN server with loopback peers allowed, reached over UDP, TCP and TLS
//! (`ICEBREAK_TURN_URL`, `_TCP_URL`, `ICEBREAK_TURNS_URL`, and
//! `ICEBREAK_TURN_USER`, `_PASSWORD`), and for TLS `SSL_CERT_FILE` naming
//! the certificate authority that signed its certificate;
//! docs/matrix/rust-webrtc.md gives a coturn container.
//! `ICEBREAK_LIVEKIT_URL`, `_KEY` and `_SECRET` point it at another server.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use icebreak_livekit::{
    ConnectOptions, Connectivity, IceServer, KeyRing, RemoteAudioTrack, Room as RustRoom,
    RoomEvent as RustEvent, RoomEvents as RustEvents, TrackSource,
};
use livekit::e2ee::key_provider::{KeyDerivationAlgorithm, KeyProvider, KeyProviderOptions};
use livekit::e2ee::{E2eeOptions, EncryptionType};
use livekit::options::TrackPublishOptions;
use livekit::track::{LocalAudioTrack, LocalTrack, RemoteTrack};
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::native::NativeAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, RtcAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use livekit::{Room as LkRoom, RoomEvent as LkEvent, RoomOptions};
use livekit_api::access_token::{AccessToken, VideoGrants};
use livekit_api::services::room::{CreateRoomOptions, RoomClient};
use tokio::sync::broadcast;
use tokio::time::{Instant, timeout};

const RATE: u32 = 48_000;
/// 10 ms at 48 kHz, as capture hands it over.
const CHUNK: usize = 480;
const RUST_TONE: f32 = 440.0;
const LIBWEBRTC_TONE: f32 = 660.0;
/// How much decoded audio each side judges.
const LISTEN: Duration = Duration::from_secs(2);
const SHARED_KEY: &[u8] = b"icebreak live test shared key";

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

fn token(room: &str, identity: &str) -> String {
    AccessToken::with_api_key(
        &setting("ICEBREAK_LIVEKIT_KEY", "icebreak-test"),
        &setting(
            "ICEBREAK_LIVEKIT_SECRET",
            "icebreak-test-secret-do-not-deploy",
        ),
    )
    .with_identity(identity)
    .with_grants(VideoGrants {
        room_join: true,
        room: room.to_owned(),
        ..Default::default()
    })
    .to_jwt()
    .expect("a token")
}

/// 10 ms of a tone, continuing from sample `start`.
fn tone(frequency: f32, start: u64) -> Vec<i16> {
    (0..CHUNK as u64)
        .map(|i| {
            let t = (start + i) as f32 / RATE as f32;
            ((t * frequency * std::f32::consts::TAU).sin() * 10_000.0) as i16
        })
        .collect()
}

/// The power of `frequency` in `samples` (Goertzel).
fn power(samples: &[i16], frequency: f32) -> f64 {
    let coefficient = 2.0 * (std::f64::consts::TAU * f64::from(frequency) / f64::from(RATE)).cos();
    let (mut previous, mut before) = (0.0, 0.0);
    for &sample in samples {
        let current = f64::from(sample) + coefficient * previous - before;
        before = previous;
        previous = current;
    }
    (previous * previous + before * before - coefficient * previous * before) / samples.len() as f64
}

/// Asserts `samples` carry `expected` and not `other`.
fn assert_hears(who: &str, samples: &[i16], expected: f32, other: f32) {
    let wanted = power(samples, expected);
    let unwanted = power(samples, other);
    let energy = samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / samples.len() as f64;
    println!(
        "{who}: {} samples, rms {:.0}, {expected} Hz power {wanted:.3e}, {other} Hz power {unwanted:.3e}",
        samples.len(),
        energy.sqrt(),
    );
    assert!(energy.sqrt() > 500.0, "{who} heard silence");
    assert!(
        wanted > unwanted * 20.0,
        "{who} didn't hear the {expected} Hz tone"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_and_libwebrtc_hear_each_other() {
    Call::default().run().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_resumes_after_losing_the_signal() {
    Call {
        name: "resume",
        fault: Some(Fault::Signal),
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_rejoins_when_resuming_fails() {
    Call {
        name: "rejoin",
        encrypted: true,
        fault: Some(Fault::Session),
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_and_libwebrtc_hear_each_other_encrypted() {
    Call {
        name: "encrypted",
        encrypted: true,
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_and_libwebrtc_hear_each_other_over_ice_tcp() {
    let tcp_only = Connectivity {
        udp: false,
        tcp: true,
        relay: false,
    };
    Call {
        name: "tcp",
        connectivity: tcp_only,
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server: scripts/test-stack up"]
async fn rust_engine_resumes_over_ice_tcp() {
    // An ICE restart over TCP needs new connections: the server ties each
    // to the credentials of its first check.
    Call {
        name: "resume-tcp",
        connectivity: Connectivity {
            udp: false,
            tcp: true,
            relay: false,
        },
        fault: Some(Fault::Signal),
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server and a TURN server: docs/matrix/rust-webrtc.md"]
async fn rust_engine_and_libwebrtc_hear_each_other_through_turn() {
    Call {
        name: "turn",
        connectivity: RELAY_ONLY,
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server and a TURN server: docs/matrix/rust-webrtc.md"]
async fn rust_engine_and_libwebrtc_hear_each_other_through_turn_over_tcp() {
    Call {
        name: "turn-tcp",
        connectivity: RELAY_ONLY,
        turn: Relay::Tcp,
        ..Call::default()
    }
    .run()
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs a LiveKit server and a TURN server over TLS: docs/matrix/rust-webrtc.md"]
async fn rust_engine_and_libwebrtc_hear_each_other_through_turn_over_tls() {
    Call {
        name: "turn-tls",
        connectivity: RELAY_ONLY,
        turn: Relay::Tls,
        ..Call::default()
    }
    .run()
    .await;
}

const RELAY_ONLY: Connectivity = Connectivity {
    udp: false,
    tcp: false,
    relay: true,
};

/// How the Rust side reaches the TURN server when it's limited to relays.
#[derive(Clone, Copy)]
enum Relay {
    Udp,
    Tcp,
    Tls,
}

impl Relay {
    fn url(self) -> String {
        match self {
            Self::Udp => setting("ICEBREAK_TURN_URL", "turn:127.0.0.1:3479?transport=udp"),
            Self::Tcp => setting("ICEBREAK_TURN_TCP_URL", "turn:127.0.0.1:3479?transport=tcp"),
            Self::Tls => setting("ICEBREAK_TURNS_URL", "turns:localhost:5349?transport=tcp"),
        }
    }
}

/// One call between the two sides.
struct Call {
    name: &'static str,
    encrypted: bool,
    connectivity: Connectivity,
    turn: Relay,
    /// What breaks on the Rust side once both hear each other; both
    /// listen again after it recovered.
    fault: Option<Fault>,
}

#[derive(Clone, Copy)]
enum Fault {
    /// The signal connection drops: the session resumes.
    Signal,
    /// The signal drops and the publisher breaks for good: resuming fails
    /// and the room is joined again.
    Session,
}

impl Default for Call {
    fn default() -> Self {
        Self {
            name: "clear",
            encrypted: false,
            connectivity: Connectivity::default(),
            turn: Relay::Udp,
            fault: None,
        }
    }
}

impl Call {
    async fn run(self) {
        hear_each_other(self).await;
    }
}

/// Collects `LISTEN` of decoded audio after skipping half a second, while
/// the codec and jitter settle.
async fn listen(mut next: impl AsyncFnMut() -> Vec<i16>) -> Vec<i16> {
    let mut heard = Vec::new();
    while heard.len() < (RATE as usize / 2 + RATE as usize * LISTEN.as_secs() as usize) {
        heard.extend(next().await);
    }
    heard.split_off(RATE as usize / 2)
}

async fn hear_each_other(call: Call) {
    let Call {
        name,
        encrypted,
        connectivity,
        turn,
        fault,
    } = call;
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("ICEBREAK_LOG")
                .unwrap_or_else(|_| "icebreak_livekit=debug,str0m=info".into()),
        )
        .try_init();
    let url = setting("ICEBREAK_LIVEKIT_URL", "ws://localhost:17880");
    let room = format!("rust-webrtc-{}-{name}", std::process::id());
    let api = url.replacen("ws", "http", 1);
    RoomClient::with_api_key(
        &api,
        &setting("ICEBREAK_LIVEKIT_KEY", "icebreak-test"),
        &setting(
            "ICEBREAK_LIVEKIT_SECRET",
            "icebreak-test-secret-do-not-deploy",
        ),
    )
    .create_room(&room, CreateRoomOptions::default())
    .await
    .expect("the test room");

    // The Rust engine joins and sends 440 Hz.
    let started = Instant::now();
    let encryption = encrypted.then(|| {
        let keys = KeyRing::default();
        keys.set_shared_key(0, SHARED_KEY);
        Arc::new(keys)
    });
    let turn = IceServer {
        urls: vec![turn.url()],
        username: setting("ICEBREAK_TURN_USER", "icebreak"),
        credential: setting("ICEBREAK_TURN_PASSWORD", "icebreak"),
    };
    let options = ConnectOptions {
        encryption,
        connectivity,
        ice_servers: if connectivity.relay && !connectivity.udp {
            vec![turn]
        } else {
            Vec::new()
        },
        ..ConnectOptions::default()
    };
    let (rust, mut rust_events) = RustRoom::connect(&url, &token(&room, "rust"), options)
        .await
        .expect("the Rust engine joins");
    let microphone = rust
        .publish_audio("microphone", TrackSource::Microphone, false, false)
        .await
        .expect("the Rust engine publishes");
    println!(
        "Rust engine joined and published in {:?}",
        started.elapsed()
    );
    let rust_sender = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for chunk in 0u64.. {
            tick.tick().await;
            if microphone
                .capture(&tone(RUST_TONE, chunk * CHUNK as u64), RATE, 1)
                .await
                .is_err()
            {
                break;
            }
        }
    });

    // libwebrtc joins and sends 660 Hz.
    let mut lk_options = RoomOptions::default();
    if encrypted {
        let key_options = KeyProviderOptions {
            key_derivation_algorithm: KeyDerivationAlgorithm::HKDF,
            ..Default::default()
        };
        lk_options.encryption = Some(E2eeOptions {
            encryption_type: EncryptionType::Gcm,
            key_provider: KeyProvider::with_shared_key(key_options, SHARED_KEY.to_vec()),
        });
    }
    let (libwebrtc, mut lk_events) = LkRoom::connect(&url, &token(&room, "libwebrtc"), lk_options)
        .await
        .expect("libwebrtc joins");
    let source = NativeAudioSource::new(AudioSourceOptions::default(), RATE, 1, 100);
    let track =
        LocalAudioTrack::create_audio_track("microphone", RtcAudioSource::Native(source.clone()));
    libwebrtc
        .local_participant()
        .publish_track(
            LocalTrack::Audio(track),
            TrackPublishOptions {
                source: livekit::track::TrackSource::Microphone,
                ..Default::default()
            },
        )
        .await
        .expect("libwebrtc publishes");
    let lk_sender = tokio::spawn(async move {
        for chunk in 0u64.. {
            let frame = AudioFrame {
                data: tone(LIBWEBRTC_TONE, chunk * CHUNK as u64).into(),
                sample_rate: RATE,
                num_channels: 1,
                samples_per_channel: CHUNK as u32,
            };
            // Paced by the source's queue.
            if source.capture_frame(&frame).await.is_err() {
                break;
            }
        }
    });

    let (rust_track, mut stream) = timeout(Duration::from_secs(30), async {
        tokio::join!(
            rust_subscribes(&mut rust_events, None),
            libwebrtc_subscribes(&mut lk_events, encrypted)
        )
    })
    .await
    .expect("both sides subscribe within 30 s");
    println!("both subscribed after {:?}", started.elapsed());
    both_hear(&rust_track, &mut stream).await;
    println!(
        "Rust engine: {} packets received",
        rust_track.packets_received()
    );

    if let Some(fault) = fault {
        let lost = Instant::now();
        match fault {
            Fault::Signal => rust.simulate_signal_loss().await,
            Fault::Session => rust.simulate_session_loss().await,
        }
        // A rejoined room subscribes anew, maybe before it says so.
        let mut subscribed = None;
        timeout(Duration::from_secs(60), async {
            loop {
                match rust_events.recv().await.expect("Rust room events") {
                    RustEvent::Reconnected => break,
                    RustEvent::Disconnected { reason } => panic!("the room ended: {reason}"),
                    RustEvent::TrackSubscribed { track } if track.participant() == "libwebrtc" => {
                        subscribed = Some(track);
                    }
                    other => println!("Rust engine: {other:?}"),
                }
            }
        })
        .await
        .expect("the Rust engine recovers within 60 s");
        println!("Rust engine recovered in {:?}", lost.elapsed());
        let (rust_track, mut stream) = match fault {
            Fault::Signal => (rust_track, stream),
            Fault::Session => timeout(Duration::from_secs(30), async {
                tokio::join!(
                    rust_subscribes(&mut rust_events, subscribed),
                    libwebrtc_subscribes(&mut lk_events, encrypted)
                )
            })
            .await
            .expect("both sides subscribe again within 30 s"),
        };
        both_hear(&rust_track, &mut stream).await;
    }

    rust_sender.abort();
    lk_sender.abort();
    rust.close().await;
    let _ = libwebrtc.close().await;
}

/// The Rust engine's track of libwebrtc's tone, once subscribed.
async fn rust_subscribes(
    events: &mut RustEvents,
    already: Option<RemoteAudioTrack>,
) -> RemoteAudioTrack {
    if let Some(track) = already {
        return track;
    }
    loop {
        match events.recv().await.expect("Rust room events") {
            RustEvent::TrackSubscribed { track } if track.participant() == "libwebrtc" => {
                break track;
            }
            other => println!("Rust engine: {other:?}"),
        }
    }
}

/// libwebrtc's stream of the Rust engine's tone, once subscribed.
async fn libwebrtc_subscribes(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<LkEvent>,
    encrypted: bool,
) -> NativeAudioStream {
    let track = loop {
        match events.recv().await.expect("libwebrtc room events") {
            LkEvent::TrackSubscribed {
                track: RemoteTrack::Audio(track),
                publication,
                participant,
            } if participant.identity().as_str() == "rust" => {
                let expected = if encrypted {
                    EncryptionType::Gcm
                } else {
                    EncryptionType::None
                };
                assert_eq!(publication.encryption_type(), expected);
                break track;
            }
            _ => {}
        }
    };
    NativeAudioStream::new(track.rtc_track(), RATE as i32, 1)
}

/// Each side hears the other's tone, from now on.
async fn both_hear(rust_track: &RemoteAudioTrack, stream: &mut NativeAudioStream) {
    let mut frames = rust_track.frames();
    while stream.next().now_or_never().is_some() {}
    let rust_heard = listen(async || {
        loop {
            match frames.recv().await {
                Ok(frame) => break frame.samples.to_vec(),
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(error) => panic!("decoded frames: {error}"),
            }
        }
    });
    let libwebrtc_heard =
        listen(async || stream.next().await.expect("libwebrtc frames").data.to_vec());
    let (rust_heard, libwebrtc_heard) = timeout(Duration::from_secs(30), async {
        tokio::join!(rust_heard, libwebrtc_heard)
    })
    .await
    .expect("both sides hear audio within 30 s");
    assert_hears("Rust engine", &rust_heard, LIBWEBRTC_TONE, RUST_TONE);
    assert_hears("libwebrtc", &libwebrtc_heard, RUST_TONE, LIBWEBRTC_TONE);
}
