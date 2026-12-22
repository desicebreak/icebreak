//! Calls: voice, cameras and Go Live.

use super::*;

mod calls_and_goes_live;
mod calls_in_dms;
mod dropping;
#[cfg(target_os = "linux")]
mod goes_live_from_the_gpu;
mod streams_av1_with_viewer;
mod streams_gpu_codec_until;
mod streams_in_step;
#[cfg(target_os = "linux")]
mod watches_ten_bit_from_the_gpu;

use dropping::*;
use streams_av1_with_viewer::*;
use streams_gpu_codec_until::*;

/// The bits a pixel a frame the streams these tests send take: a share's
/// Balanced bitrate.
const BALANCED: f64 = 0.07;

/// A call's audio: the loudest sample heard from each user.
#[derive(Default)]
struct Hearer(std::sync::Mutex<std::collections::HashMap<u64, i16>>);

impl Listener for Hearer {
    fn tick(&self, voices: &[(u64, &[i16])]) {
        let mut heard = self.0.lock().unwrap();
        for (user, samples) in voices {
            let loudest = samples
                .iter()
                .map(|sample| sample.saturating_abs())
                .max()
                .unwrap_or(0);
            let entry = heard.entry(*user).or_default();
            *entry = (*entry).max(loudest);
        }
    }
    fn disconnected(&self, reason: &str) {
        panic!("voice disconnected: {reason}");
    }
}

/// What the fake heard from the call connection that identified with `token`.
fn call_audio(server: &str, token: &str) -> serde_json::Value {
    let calls: serde_json::Value =
        serde_json::from_str(&control(server, "GET", "/_control/call-audio", "")).unwrap();
    calls
        .as_object()
        .unwrap()
        .values()
        .rev()
        .find(|call| call["token"] == token)
        .cloned()
        .unwrap_or_default()
}

/// What the fake knows of cameras in calls: what Alice's sent, what each
/// call connection asked for, and Bob's camera sent to them.
fn call_video(server: &str) -> serde_json::Value {
    serde_json::from_str(&control(server, "GET", "/_control/call-video", "")).unwrap()
}

/// Cameras both ways in Alice's call in `channel` of `guild`, whose
/// connection identified with `token`. Alice films: Discord hears of it in
/// her voice state and op 12, and her frames go out, one resent when the
/// fake reports it lost. Bob films: his frames come in whole once asked for,
/// one repaired, and stop when no longer wanted or when he stops.
async fn cameras_in_call(
    server: &str,
    discord: &Discord,
    call: &mut Call,
    (guild, channel, token): (&str, &str, &str),
    bob: u64,
) {
    let me = discord.snapshots().borrow().user_id.clone().unwrap();
    let filming = |user: &str, on: bool| {
        let user = user.to_owned();
        let channel = channel.to_owned();
        move |snapshot: &Snapshot| {
            snapshot.voice.get(&channel).is_some_and(|members| {
                members
                    .iter()
                    .any(|member| member.user_id == user && member.video == on)
            })
        }
    };
    let frames = call.video_frames().expect("the call's camera frames");
    assert!(call.video_frames().is_none(), "one taker");

    discord.set_self(guild, channel, false, false, true);
    snapshot_where(discord, filming(&me, true)).await;
    let camera = call.film(320, 180, 10);
    let recorded = recording(Codec::H264);
    for (index, data) in recorded.iter().take(10).enumerate() {
        camera.send(Frame {
            data: data.clone().into(),
            codec: Codec::H264,
            timestamp: index as u32 * 9000,
            keyframe: index == 0,
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let mine = |video: &serde_json::Value| {
        video["cameras"]
            .as_array()
            .unwrap()
            .iter()
            .find(|camera| camera["stream"] == format!("call:{token}"))
            .cloned()
            .unwrap_or_default()
    };
    until("Alice's camera went out", || {
        let sent = mine(&call_video(server));
        sent["frames"].as_u64() >= Some(10) && sent["retransmitted"] == 1
    })
    .await;
    let sent = mine(&call_video(server));
    assert_eq!(sent["codec"], "H264", "{sent}");
    assert_eq!(
        (sent["width"].as_u64(), sent["height"].as_u64()),
        (Some(320), Some(180))
    );
    assert_eq!(
        sent["announced"],
        serde_json::json!({"type": "fixed", "width": 320, "height": 180})
    );
    assert!(sent["keyframes"].as_u64() >= Some(1), "{sent}");
    assert_eq!(
        (
            &sent["undecryptable"],
            &sent["unattached"],
            &sent["badRetransmissions"]
        ),
        (
            &serde_json::json!(0),
            &serde_json::json!(0),
            &serde_json::json!(0)
        ),
        "{sent}"
    );
    assert!(sent["senderReports"].as_u64() >= Some(1), "{sent}");
    drop(camera);
    discord.set_self(guild, channel, false, false, false);
    until("Alice's camera stopped", || {
        mine(&call_video(server))["stops"] == 1
    })
    .await;
    snapshot_where(discord, filming(&me, false)).await;

    // Bob's camera, asked for at full quality for a 320 by 180 tile.
    call.want_video([(bob, (100, 320 * 180))].into());
    post_control(server, "/_control/camera", "");
    snapshot_where(discord, filming(&bob.to_string(), true)).await;
    let mut came = vec![];
    timeout(WAIT, async {
        while came.len() < 12 {
            match frames.try_recv() {
                Ok(frame) => came.push(frame),
                Err(_) => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("only {} of Bob's frames came", came.len()));
    let expected = recording(Codec::H264);
    assert!(came[0].keyframe, "Bob's camera starts with a keyframe");
    for (index, frame) in came.iter().enumerate() {
        assert_eq!((frame.user, frame.codec), (bob, Codec::H264));
        assert!(frame.data == expected[index], "Bob's frame {index} differs");
    }
    let watched = call_video(server);
    assert!(
        watched["repairs"]["nacks"].as_u64() >= Some(1)
            && watched["repairs"]["resent"].as_u64() >= Some(1),
        "{watched}"
    );
    // Off screen: asked for at no quality, and no longer sent.
    call.want_video(std::collections::HashMap::new());
    until("Bob's camera was no longer asked for", || {
        call_video(server)["wants"]
            .as_object()
            .unwrap()
            .values()
            .any(|wants| wants["6001"] == 0)
    })
    .await;
    let sent_to = || {
        call_video(server)["watchers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|watcher| watcher["framesSent"].as_u64().unwrap())
            .sum::<u64>()
    };
    let stopped = sent_to();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sent_to(), stopped, "Bob's camera still came");
    post_control(server, "/_control/camera?off", "");
    snapshot_where(discord, filming(&bob.to_string(), false)).await;
    while frames.try_recv().is_ok() {}
}

/// Speaks `frames` 20 ms frames of a tone into the microphone, in time.
async fn say(microphone: &icebreak_discord_voice_net::voice::Microphone, frames: usize) {
    for frame in 0..frames {
        let tone: Vec<f32> = (0..icebreak_discord_voice_net::voice::FRAME)
            .map(|at| {
                let t = (frame * icebreak_discord_voice_net::voice::FRAME + at) as f32 / 48_000.0;
                (t * 440.0 * std::f32::consts::TAU).sin() * 0.4
            })
            .collect();
        microphone.push(&tone);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The recordings the fake streams as Bob, as Icebreak should reassemble them.
fn recording(codec: Codec) -> Vec<Vec<u8>> {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testing/fixtures");
    match codec {
        // IVF: a header, then frames after 12-byte headers with their size.
        Codec::Vp8 | Codec::Vp9 => {
            let name = if codec == Codec::Vp8 {
                "stream-vp8.ivf"
            } else {
                "stream-vp9.ivf"
            };
            let file = std::fs::read(fixtures.join(name)).unwrap();
            let mut at = usize::from(u16::from_le_bytes([file[6], file[7]]));
            let mut frames = vec![];
            while at + 12 <= file.len() {
                let size = u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
                frames.push(file[at + 12..at + 12 + size].to_vec());
                at += 12 + size;
            }
            frames
        }
        // OBUs, split into temporal units at their delimiters, as Icebreak
        // reassembles them: without the delimiter, each OBU giving its size
        // but the last, as DAVE leaves it.
        Codec::Av1 => {
            let file = std::fs::read(fixtures.join("stream-av1.obu")).unwrap();
            let mut frames: Vec<Vec<u8>> = vec![];
            let mut at = 0;
            while at < file.len() {
                // Each OBU gives its size, which fits in one LEB128 byte or two.
                let (size, used) = match file[at + 1] {
                    low if low & 0x80 == 0 => (usize::from(low), 1),
                    low => (usize::from(low & 0x7f) | usize::from(file[at + 2]) << 7, 2),
                };
                let end = at + 1 + used + size;
                if file[at] >> 3 & 0x0f == 2 {
                    frames.push(vec![]);
                }
                frames.last_mut().unwrap().extend_from_slice(&file[at..end]);
                at = end;
            }
            frames
                .iter()
                .map(|unit| {
                    let elements = icebreak_discord_voice_net::rtp::obu_elements(unit).unwrap();
                    let mut frame = vec![];
                    for (index, element) in elements.iter().enumerate() {
                        if index + 1 == elements.len() {
                            frame.extend_from_slice(element);
                            break;
                        }
                        // libaom's OBUs have no extension byte, and sizes
                        // up to 16383 take two LEB128 bytes at most.
                        let size = element.len() - 1;
                        frame.push(element[0] | 0x02);
                        match size {
                            ..128 => frame.push(size as u8),
                            _ => frame.extend_from_slice(&[size as u8 | 0x80, (size >> 7) as u8]),
                        }
                        frame.extend_from_slice(&element[1..]);
                    }
                    frame
                })
                .collect()
        }
        // Annex B, split at access unit delimiters, which aren't sent; each
        // unit gets a four-byte start code.
        Codec::H264 | Codec::H265 => {
            let (name, delimiter): (_, fn(&[u8]) -> bool) = match codec {
                Codec::H264 => ("stream-h264.h264", |unit: &[u8]| unit[0] & 0x1f == 9),
                _ => ("stream-h265.h265", |unit: &[u8]| unit[0] >> 1 & 0x3f == 35),
            };
            let file = std::fs::read(fixtures.join(name)).unwrap();
            let starts: Vec<usize> = (0..file.len() - 2)
                .filter(|&at| file[at..at + 3] == [0, 0, 1])
                .map(|at| at + 3)
                .collect();
            let mut frames: Vec<Vec<u8>> = vec![];
            for (index, &start) in starts.iter().enumerate() {
                let mut end = starts.get(index + 1).map_or(file.len(), |next| next - 3);
                if file[end - 1] == 0 {
                    end -= 1;
                }
                let unit = &file[start..end];
                if delimiter(unit) || frames.is_empty() {
                    frames.push(vec![]);
                }
                if !delimiter(unit) {
                    frames.last_mut().unwrap().extend_from_slice(&[0, 0, 0, 1]);
                    frames.last_mut().unwrap().extend_from_slice(unit);
                }
            }
            frames.retain(|frame| !frame.is_empty());
            frames
        }
    }
}

/// Watches Bob's stream, decoding `decodes`, until `count` frames arrive,
/// and checks his sound came too: the fake sends Opus silence.
fn watch_frames(
    watched: &icebreak_discord_proto::stream::StreamServer,
    decodes: Vec<Codec>,
    count: usize,
) -> Vec<(Codec, Vec<u8>, bool)> {
    let mut receiver = StreamReceiver::start(watched.clone(), decodes).unwrap();
    let sounds = receiver.take_sounds().unwrap();
    assert!(receiver.take_sounds().is_none(), "one player");
    let deadline = std::time::Instant::now() + WAIT;
    let mut frames = vec![];
    while frames.len() < count {
        assert!(
            std::time::Instant::now() < deadline,
            "only {} frames arrived: {:?}",
            frames.len(),
            receiver.link()
        );
        if let Some(frame) = receiver.next(Duration::from_millis(100)) {
            frames.push((frame.codec, frame.data, frame.keyframe));
        }
    }
    assert_eq!(receiver.link(), Link::Connected);
    // What the call's details show, which the connection copies out once a
    // second.
    while receiver.received().video_packets == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "no tally of what came"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let received = receiver.received();
    assert!(received.video_bytes > 0, "{received:?}");
    assert!(received.lost <= received.video_packets, "{received:?}");
    let heard: Vec<_> = sounds.try_iter().collect();
    assert!(heard.len() >= 5, "only {} sounds arrived", heard.len());
    assert!(heard.iter().all(|sound| sound.opus == [0xf8, 0xff, 0xfe]));
    // Each in its place in the streamer's numbering; a full queue drops
    // some, so later is all that holds.
    assert!(
        heard.windows(2).all(|pair| pair[1]
            .sequence
            .wrapping_sub(pair[0].sequence)
            .wrapping_sub(1)
            < 0x8000),
        "{:?}",
        heard.iter().map(|sound| sound.sequence).collect::<Vec<_>>()
    );
    frames
}
