//! Live: the pure-Rust engine's camera follows what its link carries.
//!
//! The test narrows the sender's link to the server with `tc` and widens it
//! again, and prints each second what each layer aims for, as str0m's
//! estimate shares it out, and what reaches a viewer watching at full size;
//! then, for the 10 s after the link narrowed, each change of the layers'
//! aims and of the viewer's picture, and the longest it went without one.
//! It runs inside the stack's network namespace, where `tc` works without
//! root, and shapes only what the sender's sockets send to the server's
//! media port, 50100, on `lo`: its media. Neither what the server sends the
//! viewer nor the viewer's feedback is held back.
//!
//! ```sh
//! scripts/test-stack up
//! cargo test --profile fast -p icebreak-matrix \
//!   link_tests --no-run   # prints the test binary
//! ns=$(podman inspect icebreak-test-livekit-1 --format '{{.NetworkSettings.SandboxKey}}')
//! tc=$(nix build --no-link --print-out-paths "nixpkgs#iproute2^out")/bin/tc
//! nix develop path:./nix --command podman unshare nsenter --net="$ns" \
//!   env ICEBREAK_TC="$tc" <test binary> link_tests --ignored --nocapture
//! ```

use std::collections::HashSet;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use icebreak_discord_voice_net::rtp::Codec;
use icebreak_livekit::{ConnectOptions, Room};
use icebreak_media::decode::Decoder;
use icebreak_model::picture::I420;
use livekit_api::services::room::{CreateRoomOptions, RoomClient};
use matrix_rtc_media::{MediaStreamKind, PublishOptions, VideoSourceConfig};

use super::send_tests::{KEY, SECRET, URL, next, subscribed, token};
use super::sending;
use super::video::VideoSources;
use crate::voice::rust_simulcast::{Layered, Simulcast, camera_layers};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
/// The narrow link: what a poor uplink carries.
const NARROW: &str = "700kbit";

/// `tc` on `lo`, as `ICEBREAK_TC` names it.
fn tc(args: &str) {
    let tc = std::env::var("ICEBREAK_TC").expect(
        "ICEBREAK_TC names tc, and the test runs in the stack's network namespace: \
         see this module's doc",
    );
    let status = Command::new(tc)
        .args(args.split_whitespace())
        .status()
        .expect("tc runs");
    assert!(status.success(), "tc {args}");
}

/// Sends the media going to the server through a netem queue, taken away
/// again when dropped.
struct Link;

impl Link {
    /// Shapes what goes from the UDP ports `from` to the server.
    fn shape<'a>(from: impl Iterator<Item = &'a u16>) -> Self {
        let _ = Command::new(std::env::var("ICEBREAK_TC").unwrap_or_default())
            .args(["qdisc", "del", "dev", "lo", "root"])
            .status();
        tc("qdisc add dev lo root handle 1: prio");
        tc("qdisc add dev lo parent 1:3 handle 30: netem delay 10ms limit 1000");
        let mut any = false;
        for port in from {
            any = true;
            tc(&format!(
                "filter add dev lo parent 1: protocol ip prio 1 u32 match ip protocol 17 0xff \
                 match ip sport {port} 0xffff match ip dport 50100 0xffff flowid 1:3"
            ));
        }
        assert!(any, "the sender has a UDP socket");
        Self
    }

    /// Narrows the link to `rate`, with a queue of 60 packets: delay grows,
    /// then packets drop, as on a slow uplink. `None` widens it again: to a
    /// gigabit, as netem keeps a rate a change doesn't name.
    fn rate(&self, rate: Option<&str>) {
        let (rate, limit) = rate.map_or(("1gbit", 1000), |rate| (rate, 60));
        tc(&format!(
            "qdisc change dev lo parent 1:3 handle 30: netem delay 10ms rate {rate} limit {limit}"
        ));
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        tc("qdisc del dev lo root");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs the local stack and its network namespace: see the module doc"]
async fn rust_engine_follows_a_narrow_link() {
    crate::test_support::logging();
    let before = udp_ports();
    let room = format!("rust-webrtc-link-{}", std::process::id());
    RoomClient::with_api_key(&URL.replacen("ws", "http", 1), KEY, SECRET)
        .create_room(&room, CreateRoomOptions::default())
        .await
        .expect("the test room");
    let (sender, _sender_events) =
        Room::connect(URL, &token(&room, "sender"), ConnectOptions::default())
            .await
            .expect("the sender joins");
    let link = Link::shape(udp_ports().difference(&before));
    let source = Layered::new(camera_layers(WIDTH, HEIGHT));
    let sources = VideoSources::default();
    sources.set(MediaStreamKind::Camera, source.clone());
    let config = VideoSourceConfig {
        width: WIDTH,
        height: HEIGHT,
    };
    let track = sending::publish(&sender, &sources, &PublishOptions::camera(config))
        .await
        .expect("the camera is published");
    let filming = film(source.clone());

    let (viewer, mut events) =
        Room::connect(URL, &token(&room, "viewer"), ConnectOptions::default())
            .await
            .expect("the viewer joins");
    let remote = subscribed(&mut events).await;
    remote.set_view(Some((0, 0))).await;
    let seen = Arc::new(Counts::default());
    let watching = tokio::spawn(watch(remote.frames(), Arc::clone(&seen)));
    let aiming = tokio::spawn(aims(source.clone(), Arc::clone(&seen)));

    let started = Instant::now();
    let mut narrowed = started;
    let phases = [(None, 15), (Some(NARROW), 25), (None, 25)];
    let mut ends = Vec::new();
    for (rate, seconds) in phases {
        link.rate(rate);
        if rate.is_some() {
            narrowed = Instant::now();
        }
        println!(
            "{:>5.1} s: link {}",
            started.elapsed().as_secs_f32(),
            rate.unwrap_or("open")
        );
        let mut samples = Vec::new();
        for _ in 0..seconds {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let sample = Sample {
                aims: source.aims(),
                seen: seen.take(),
            };
            println!("{:>5.1} s: {sample}", started.elapsed().as_secs_f32());
            samples.push(sample);
        }
        ends.push(samples);
    }

    let stall = seen.narrowing(narrowed, started);

    // Open: the largest layer sends.
    assert!(
        ends[0].last().unwrap().aims[0].is_some(),
        "the largest layer sends"
    );
    // Narrow: within 15 s the largest layer pauses and the rest fit the
    // link; the viewer keeps getting pictures, smaller ones.
    let narrow = &ends[1][15..];
    for sample in narrow {
        assert_eq!(sample.aims[0], None, "the largest layer pauses");
        let total: u32 = sample.aims.iter().flatten().sum();
        assert!(total < 700_000, "the layers fit the link: {sample}");
        assert!(sample.seen.frames > 15, "pictures keep coming: {sample}");
        assert!(
            sample.seen.height < HEIGHT,
            "a smaller layer reaches the viewer"
        );
    }
    // Open again: the largest layer comes back within 20 s.
    assert!(
        ends[2][20..].iter().all(|sample| sample.aims[0].is_some()),
        "the largest layer comes back"
    );
    // About a second when the estimate falls at once: what the link still
    // holds of the largest layer, LiveKit's stream tracker seeing it stop,
    // and a keyframe on the smaller one through the full link. More when
    // the estimate falls late, or the link drops part of that keyframe.
    assert!(
        stall < Duration::from_millis(2500),
        "the viewer waits {stall:?} for a smaller picture"
    );
    let last = ends[2].last().unwrap();
    assert_eq!(
        last.seen.height, HEIGHT,
        "the viewer sees the full picture again"
    );

    watching.abort();
    aiming.abort();
    viewer.close().await;
    track.unpublish().await.expect("the camera is unpublished");
    filming.store(true, Ordering::Relaxed);
    sender.close().await;
}

/// The UDP ports bound in this network namespace.
fn udp_ports() -> HashSet<u16> {
    let table = std::fs::read_to_string("/proc/net/udp").expect("the UDP sockets");
    table
        .lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().nth(1)?.split(':').nth(1))
        .filter_map(|port| u16::from_str_radix(port, 16).ok())
        .collect()
}

/// What reached the viewer in a second.
#[derive(Clone, Copy, Debug)]
struct Seen {
    bytes: u64,
    frames: u64,
    height: u32,
}

/// What reaches the viewer: bytes, frames and the last picture's height;
/// and when each frame came, and each change in what the layers aim for.
#[derive(Default)]
struct Counts([AtomicU64; 3], Mutex<Timeline>);

#[derive(Default)]
struct Timeline {
    /// When, the picture's height, and whether it's a keyframe.
    frames: Vec<(Instant, u32, bool)>,
    aims: Vec<(Instant, Vec<Option<u32>>)>,
}

impl Counts {
    /// Prints what happened in the 10 s after the link narrowed at `at`:
    /// the layers' aims and the viewer's pauses and changes of size. Returns
    /// the longest the viewer went without a picture.
    fn narrowing(&self, at: Instant, started: Instant) -> Duration {
        let timeline = self.1.lock().unwrap();
        let since = |when: Instant| when.saturating_duration_since(started).as_secs_f32();
        let window = at..at + Duration::from_secs(10);
        let mut events: Vec<(Instant, String)> = timeline
            .aims
            .iter()
            .filter(|(when, _)| window.contains(when))
            .map(|(when, aims)| (*when, format!("layers aim for {aims:?}")))
            .collect();
        let mut longest = Duration::ZERO;
        let mut last: Option<(Instant, u32)> = None;
        for &(when, height, keyframe) in timeline.frames.iter().filter(|(when, ..)| *when >= at) {
            if let Some((before, rows)) = last {
                let gap = when - before;
                if when < window.end || before < window.end {
                    longest = longest.max(gap);
                }
                if window.contains(&when) && (gap > Duration::from_millis(150) || rows != height) {
                    events.push((
                        when,
                        format!("viewer: {height} rows after {gap:?}, keyframe {keyframe}"),
                    ));
                }
            }
            last = Some((when, height));
        }
        events.sort_by_key(|(when, _)| *when);
        println!("narrowed at {:.2} s:", since(at));
        for (when, event) in events {
            println!(
                "  {:>6.2} s (+{:>4} ms): {event}",
                since(when),
                (when - at).as_millis()
            );
        }
        println!("  longest without a picture: {longest:?}");
        longest
    }

    /// What came since the last time, and the height now.
    fn take(&self) -> Seen {
        let [bytes, frames, height] = &self.0;
        Seen {
            bytes: bytes.swap(0, Ordering::Relaxed),
            frames: frames.swap(0, Ordering::Relaxed),
            height: height.load(Ordering::Relaxed) as u32,
        }
    }
}

/// One second of the test.
struct Sample {
    aims: Vec<Option<u32>>,
    seen: Seen,
}

impl std::fmt::Display for Sample {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let aims: Vec<String> = self
            .aims
            .iter()
            .map(|aim| aim.map_or_else(|| "off".to_owned(), |bits| format!("{}k", bits / 1000)))
            .collect();
        write!(
            f,
            "layers {} | viewer {} kbit/s, {} fps, {} rows",
            aims.join(" "),
            self.seen.bytes * 8 / 1000,
            self.seen.frames,
            self.seen.height
        )
    }
}

/// Counts what reaches the viewer, decoding it for the picture's height.
async fn watch(
    mut frames: tokio::sync::broadcast::Receiver<icebreak_livekit::EncodedFrame>,
    counts: Arc<Counts>,
) {
    let mut decoder = Decoder::with_threads(Codec::H264, 2).expect("an H264 decoder");
    loop {
        let frame = next(&mut frames, Duration::from_secs(30)).await;
        let [bytes, count, height] = &counts.0;
        bytes.fetch_add(frame.data.len() as u64, Ordering::Relaxed);
        count.fetch_add(1, Ordering::Relaxed);
        if let Ok(Some(picture)) = decoder.decode(&frame.data) {
            height.store(u64::from(picture.i420().height), Ordering::Relaxed);
        }
        let rows = height.load(Ordering::Relaxed) as u32;
        let mut timeline = counts.1.lock().unwrap();
        timeline.frames.push((Instant::now(), rows, frame.keyframe));
    }
}

/// Notes each change in what the sender's layers aim for.
async fn aims(source: Arc<Layered>, counts: Arc<Counts>) {
    let mut last = Vec::new();
    loop {
        let aims = source.aims();
        if aims != last {
            counts
                .1
                .lock()
                .unwrap()
                .aims
                .push((Instant::now(), aims.clone()));
            last = aims;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Films a picture no encoder can squeeze below what it aims for: moving
/// stripes under noise, 30 frames a second.
fn film(source: Arc<Layered>) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = Arc::clone(&stop);
    std::thread::spawn(move || {
        let mut simulcast = Simulcast::new(source, 30, Instant::now());
        let (width, height) = (WIDTH as usize, HEIGHT as usize);
        let mut y = vec![0u8; width * height];
        let (u, v) = (
            vec![90u8; width * height / 4],
            vec![160u8; width * height / 4],
        );
        let mut noise = 0x2545_f491_u32;
        let mut count = 0usize;
        while !stopping.load(Ordering::Relaxed) {
            for (at, pixel) in y.iter_mut().enumerate() {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let stripe = (at % width + count * 8) % 256;
                *pixel = (stripe as u8 / 2).wrapping_add((noise & 0x3f) as u8);
            }
            simulcast.encode(&I420 {
                width: WIDTH,
                height: HEIGHT,
                y: &y,
                u: &u,
                v: &v,
                strides: [WIDTH, WIDTH / 2, WIDTH / 2],
            });
            count += 1;
            std::thread::sleep(Duration::from_millis(33));
        }
    });
    stop
}
