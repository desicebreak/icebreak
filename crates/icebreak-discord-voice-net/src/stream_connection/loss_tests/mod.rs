//! A Go Live stream across a lossy path, end to end: a fake stream server
//! does the voice handshake with a real [`StreamSender`] and a real
//! [`StreamReceiver`], then relays their UDP both ways as Discord's stream
//! server does, dropping packets in bursts and delaying them. The sender is
//! fed frames shaped like x264's (a keyframe when asked and every 3 s), and
//! what the viewer gets is checked as a decoder would take it: byte for byte,
//! and every frame that isn't a keyframe following the one before it.

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use futures_util::{SinkExt, StreamExt};

use serde_json::{Value, json};

use tokio::{
    net::{TcpListener, UdpSocket},
    sync::mpsc,
};

use tokio_tungstenite::tungstenite::Message;

use super::*;

use icebreak_discord_proto::stream::StreamServer;

mod a_stream;
mod watched;

pub(crate) use watched::*;

/// Loss in bursts (Gilbert-Elliott): a run of packets lost in a row, on
/// average `burst` long, and `average` of all packets lost.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Loss {
    pub average: f64,
    pub burst: f64,
    /// A policer on the path: bit/s, and the bytes it lets through at once.
    pub policer: Option<(u64, u64)>,
}

/// One direction of the path: its loss, delay, and the state of its bursts.
struct Path {
    loss: Loss,
    delay: Duration,
    losing: bool,
    seed: u64,
    sent: u64,
    dropped: u64,
    /// The policer's bytes to spend, as of `filled`.
    tokens: f64,
    filled: Instant,
}

impl Path {
    fn new(loss: Loss, delay: Duration, seed: u64) -> Self {
        Self {
            loss,
            delay,
            losing: false,
            seed: seed | 1,
            sent: 0,
            dropped: 0,
            tokens: loss.policer.map_or(0.0, |(_, bucket)| bucket as f64),
            filled: Instant::now(),
        }
    }

    /// xorshift64*: the same losses for the same seed, run after run.
    fn uniform(&mut self) -> f64 {
        self.seed ^= self.seed >> 12;
        self.seed ^= self.seed << 25;
        self.seed ^= self.seed >> 27;
        (self.seed.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Whether the next packet is lost.
    fn drops(&mut self, length: usize) -> bool {
        let Loss {
            average,
            burst,
            policer,
        } = self.loss;
        if let Some((rate, bucket)) = policer {
            let now = Instant::now();
            self.tokens = (self.tokens + (now - self.filled).as_secs_f64() * rate as f64 / 8.0)
                .min(bucket as f64);
            self.filled = now;
            let over = self.tokens < length as f64;
            if !over {
                self.tokens -= length as f64;
            }
            self.sent += 1;
            self.dropped += u64::from(over);
            if over {
                return true;
            }
            self.sent -= 1;
        }
        if average > 0.0 {
            let into = average / (burst * (1.0 - average));
            let out = 1.0 / burst;
            let roll = self.uniform();
            self.losing = if self.losing {
                roll >= out
            } else {
                roll < into
            };
        }
        self.sent += 1;
        self.dropped += u64::from(self.losing);
        self.losing
    }
}

/// Packets on their way down a path, sent from `from` once their delay is
/// over, in the order they came.
fn delay_line(from: Arc<UdpSocket>) -> mpsc::UnboundedSender<(Instant, Vec<u8>, SocketAddr)> {
    let (line, mut waiting) = mpsc::unbounded_channel::<(Instant, Vec<u8>, SocketAddr)>();
    tokio::spawn(async move {
        while let Some((due, packet, to)) = waiting.recv().await {
            tokio::time::sleep_until(due.into()).await;
            let _ = from.send_to(&packet, to).await;
        }
    });
    line
}

/// Answers an address discovery request from `from`, as Discord's server does.
fn discovery_answer(request: &[u8], from: SocketAddr) -> Option<[u8; 74]> {
    if request.len() != 74 || request[..2] != [0, 1] {
        return None;
    }
    let mut answer = [0u8; 74];
    answer[..2].copy_from_slice(&2u16.to_be_bytes());
    answer[2..4].copy_from_slice(&70u16.to_be_bytes());
    answer[4..8].copy_from_slice(&request[4..8]);
    let ip = from.ip().to_string();
    answer[8..8 + ip.len()].copy_from_slice(ip.as_bytes());
    answer[72..].copy_from_slice(&from.port().to_be_bytes());
    Some(answer)
}

const MODE: &str = "aead_aes256_gcm_rtpsize";

const STREAMER: u64 = 6;

const STREAMER_SSRC: u32 = 10;

const VIEWER_SSRC: u32 = 20;

/// The voice gateway's side of one connection: hello and ready, then the
/// session with `key` once the client selected its protocol, then what
/// `then` sends, and heartbeat acks until the test ends.
async fn gateway(
    listener: TcpListener,
    udp_port: u16,
    ssrc: u32,
    key: [u8; 32],
    then: Vec<(u8, Value)>,
) {
    let (tcp, _) = listener.accept().await.unwrap();
    let mut ws = tokio_tungstenite::accept_async(tcp).await.unwrap();
    let send = |op: u8, data: Value| Message::text(json!({"op": op, "d": data}).to_string());
    let mut seq = 0u64;
    while let Some(Ok(message)) = ws.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        match value["op"].as_u64() {
            Some(0) => {
                ws.send(send(8, json!({"heartbeat_interval": 41_250.0})))
                    .await
                    .unwrap();
                ws.send(send(
                    2,
                    json!({
                        "ssrc": ssrc, "ip": "127.0.0.1", "port": udp_port, "modes": [MODE],
                        "streams": [{"ssrc": ssrc + 1, "rtx_ssrc": ssrc + 2, "rid": "100"}],
                    }),
                ))
                .await
                .unwrap();
            }
            Some(1) => {
                ws.send(send(
                    4,
                    json!({"mode": MODE, "secret_key": key, "dave_protocol_version": 0, "video_codec": "H264"}),
                ))
                .await
                .unwrap();
                for (op, data) in &then {
                    seq += 1;
                    let mut message = json!({"op": op, "d": data});
                    message["seq"] = seq.into();
                    ws.send(Message::text(message.to_string())).await.unwrap();
                }
            }
            Some(3) => {
                ws.send(send(6, json!({"t": value["d"]["t"]})))
                    .await
                    .unwrap();
            }
            _ => {}
        }
    }
}

/// What the path did, both ways, and what the fake server made of the
/// viewer's transport-wide feedback.
#[derive(Debug, Default)]
pub(crate) struct PathCounts {
    pub down: (u64, u64),
    pub up: (u64, u64),
    /// Feedback packets from the viewer, and the bandwidth estimates (REMB)
    /// sent to the streamer, with the lowest of them.
    pub feedback: u64,
    pub estimates: u64,
    pub lowest_estimate: Option<u64>,
}

/// The fake server's leg to the viewer, as an SFU measures one from the
/// viewer's transport-wide feedback: what it sent, by the number it gave each
/// packet, and its estimate of what the leg carries.
///
/// The estimate is a small version of libwebrtc's send-side estimator
/// (GoogCC), which an SFU running libwebrtc's transport code has: on loss over
/// 10% or a queue building (one-way delay 60 ms over the lowest), 85% of what
/// the viewer said it received over the last half second; otherwise, with
/// under 2% lost and no queue, up 8% a second, to at most 1.5 times what was
/// received. The server sends it to the streamer as a REMB, the only way a
/// server that forwards one layer can slow a stream down for a viewer.
struct Downlink {
    origin: Instant,
    next: u16,
    /// By number, modulo its size: the number, when it went out, its size,
    /// and what feedback said of it so far: nothing (0), lost (1), arrived (2).
    sent: Vec<Option<(u16, Instant, usize, u8)>>,
    /// Arrivals reported over the last half second, on the viewer's clock, with
    /// their bytes; and the statuses reported, by when the feedback came.
    acked: std::collections::VecDeque<(i64, usize)>,
    statuses: std::collections::VecDeque<(Instant, bool)>,
    /// The one-way delays (viewer's arrival clock less the send clock) of the
    /// last 10 s, by when they were measured.
    offsets: std::collections::VecDeque<(Instant, i64)>,
    estimate: Option<u64>,
    held_until: Option<Instant>,
    updated: Instant,
}

const SENT_SLOTS: usize = 8192;

impl Downlink {
    fn new() -> Self {
        Self {
            origin: Instant::now(),
            next: 1,
            sent: vec![None; SENT_SLOTS],
            acked: Default::default(),
            statuses: Default::default(),
            offsets: Default::default(),
            estimate: None,
            held_until: None,
            updated: Instant::now(),
        }
    }

    /// Numbers a packet going out to the viewer, `bytes` long.
    fn number(&mut self, bytes: usize) -> u16 {
        let sequence = self.next;
        self.next = self.next.wrapping_add(1);
        self.sent[usize::from(sequence) % SENT_SLOTS] = Some((sequence, Instant::now(), bytes, 0));
        sequence
    }

    /// Takes one feedback packet from the viewer.
    fn feedback(&mut self, feedback: &rtp::Feedback, now: Instant) {
        let mut offsets = vec![];
        for &(sequence, arrival) in &feedback.packets {
            let Some((number, sent_at, bytes, reported)) =
                &mut self.sent[usize::from(sequence) % SENT_SLOTS]
            else {
                continue;
            };
            if *number != sequence {
                continue;
            }
            match arrival {
                Some(arrival) if *reported != 2 => {
                    *reported = 2;
                    self.acked.push_back((arrival, *bytes));
                    self.statuses.push_back((now, true));
                    let sent = sent_at.duration_since(self.origin).as_micros() as i64;
                    offsets.push(arrival - sent);
                }
                None if *reported == 0 => {
                    *reported = 1;
                    self.statuses.push_back((now, false));
                }
                _ => {}
            }
        }
        while self
            .statuses
            .front()
            .is_some_and(|&(at, _)| now - at > Duration::from_millis(500))
        {
            self.statuses.pop_front();
        }
        if let Some(&(newest, _)) = self.acked.back() {
            while self
                .acked
                .front()
                .is_some_and(|&(at, _)| newest - at > 500_000)
            {
                self.acked.pop_front();
            }
        }
        if let Some(average) = offsets
            .iter()
            .sum::<i64>()
            .checked_div(offsets.len() as i64)
        {
            self.offsets.push_back((now, average));
        }
        while self
            .offsets
            .front()
            .is_some_and(|&(at, _)| now - at > Duration::from_secs(10))
        {
            self.offsets.pop_front();
        }
        self.update(now);
    }

    /// What the viewer received over the last half second, in bit/s.
    fn received(&self) -> Option<u64> {
        let (first, last) = (self.acked.front()?.0, self.acked.back()?.0);
        let span = (last - first).max(0) as u64;
        (span >= 200_000).then(|| {
            self.acked
                .iter()
                .map(|&(_, bytes)| bytes as u64)
                .sum::<u64>()
                * 8
                * 1_000_000
                / span
        })
    }

    fn update(&mut self, now: Instant) {
        let elapsed = (now - self.updated).as_secs_f64();
        self.updated = now;
        let lost = self
            .statuses
            .iter()
            .filter(|&&(_, arrived)| !arrived)
            .count();
        let loss = lost as f64 / self.statuses.len().max(1) as f64;
        let lowest = self.offsets.iter().map(|&(_, offset)| offset).min();
        let queue = self
            .offsets
            .back()
            .zip(lowest)
            .map_or(0, |(&(_, offset), lowest)| offset - lowest);
        let received = self.received();
        let held = self.held_until.is_some_and(|until| now < until);
        if (loss > 0.10 || queue > 60_000) && !held {
            if let Some(received) = received {
                let lower = received * 85 / 100;
                self.estimate = Some(
                    self.estimate
                        .map_or(lower, |estimate| estimate.min(lower))
                        .max(100_000),
                );
                self.held_until = Some(now + Duration::from_millis(300));
            }
        } else if loss < 0.02
            && queue < 25_000
            && !held
            && let (Some(estimate), Some(received)) = (self.estimate, received)
        {
            let ceiling = received * 3 / 2 + 10_000;
            let higher = (estimate as f64 * (1.0 + 0.08 * elapsed)) as u64;
            self.estimate = Some(higher.min(ceiling.max(estimate)));
        }
    }
}

/// A REMB (RTCP 206/15) from `sender`: `bitrate` bit/s for `ssrcs`.
fn remb(sender: u32, bitrate: u64, ssrcs: &[u32]) -> Vec<u8> {
    let mut exponent = 0u32;
    while bitrate >> exponent > 0x3_ffff {
        exponent += 1;
    }
    let mantissa = (bitrate >> exponent) as u32;
    let mut packet = vec![0x8f, 206];
    packet.extend_from_slice(&(4 + ssrcs.len() as u16).to_be_bytes());
    packet.extend_from_slice(&sender.to_be_bytes());
    packet.extend_from_slice(&0u32.to_be_bytes());
    packet.extend_from_slice(b"REMB");
    packet.push(ssrcs.len() as u8);
    packet.extend_from_slice(&((exponent << 18 | mantissa) & 0x00ff_ffff).to_be_bytes()[1..]);
    for ssrc in ssrcs {
        packet.extend_from_slice(&ssrc.to_be_bytes());
    }
    packet
}

/// The fake server's own SSRC, which its REMB comes from.
const SERVER_SSRC: u32 = 1;
