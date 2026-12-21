//! A jitter buffer for one sender's Opus packets: in order by sequence
//! number, waiting a little for late ones, decoding the next packet's
//! forward error correction or concealing what's lost, and skipping a quiet
//! frame now and then when the sender's clock runs fast. Discord's and
//! Matrix's calls play each speaker through one.

use std::collections::VecDeque;

use anyhow::Result;

use crate::{Decoder, Surplus};

/// Samples per channel in one 20 ms frame at 48 kHz.
pub const FRAME: usize = 960;

/// A speaker's audio starts playing once this many packets wait: 60 ms.
pub const START: usize = 3;

/// At most this many packets wait, 400 ms; beyond, the oldest go, so a
/// stall never turns into lasting delay.
pub const MOST: usize = 20;

/// A speaker missing this many packets in a row has stopped: 100 ms.
pub const GONE: u8 = 5;

/// A decoded frame quieter than this, in mean square of full scale, can be
/// skipped unheard: -50 dBFS. The end of a word, such as an "s" or a
/// vowel dying away, is often quieter than -40 dBFS, and skipping it cut
/// the word short.
const QUIET: f32 = 1e-5;

/// A frame skipped fades into the next over this many samples per channel,
/// 5 ms, so the skip doesn't click.
pub(crate) const SPLICE: usize = FRAME / 4;

/// One sender's audio on its way to the mix: packets in order, waiting a
/// little for those that come late, and decoded one 20 ms frame a tick.
pub struct Playout {
    pub(crate) decoder: Decoder,
    /// Interleaved channels decoded.
    channels: usize,
    /// Packets by sequence number, oldest first, with their RTP timestamps.
    /// An empty one is a packet end-to-end encryption dropped, which plays as
    /// nothing, unless it held 20 ms of its own.
    pub(crate) waiting: VecDeque<(u16, u32, Vec<u8>)>,
    /// The sequence number to play next, while playing.
    pub(crate) next: Option<u16>,
    /// The RTP timestamp that follows what played last: a dropped packet
    /// with it, before a packet to play with a later one, held that much of
    /// the sender's audio.
    pub(crate) follows: Option<u32>,
    /// Packets missing in a row.
    pub(crate) missing: u8,
    /// Frames skipped for the one after, and concealed, for the log.
    pub skipped: u32,
    pub concealed: u32,
    /// Whether the packets wait longer than their lateness needs, as a
    /// sender whose clock runs fast makes them.
    pub(crate) surplus: Surplus,
    /// The last packet decoded, interleaved stereo: room for the longest an
    /// Opus packet can be, 120 ms. Voice comes in 20 ms packets, but music
    /// bots that pass a source's Opus through can send 40 or 60 ms ones.
    pub(crate) pcm: Vec<i16>,
    /// What of `pcm` is still to play, 20 ms a tick.
    pub(crate) left: std::ops::Range<usize>,
}

/// The most samples per channel an Opus packet decodes to: 120 ms.
const LONGEST: usize = FRAME * 6;

/// Fades the start of a skipped frame, which carries on from what played
/// before it, into the start of the frame that plays instead.
pub(crate) fn splice(skipped: &[i16], into: &mut [i16], channels: usize) {
    for (at, (sample, old)) in into.iter_mut().zip(skipped).enumerate() {
        let weight = (at / channels) as f32 / SPLICE as f32;
        *sample = (f32::from(*old) * (1.0 - weight) + f32::from(*sample) * weight).round() as i16;
    }
}

/// Whether sequence number `a` comes before `b`, across wrapping.
pub fn before(a: u16, b: u16) -> bool {
    a != b && b.wrapping_sub(a) < 0x8000
}

impl Playout {
    /// Decodes to `channels` interleaved channels.
    pub fn new(channels: u16) -> Result<Self> {
        Ok(Self {
            decoder: Decoder::new(channels)?,
            channels: usize::from(channels),
            waiting: VecDeque::with_capacity(MOST + 1),
            next: None,
            follows: None,
            missing: 0,
            skipped: 0,
            concealed: 0,
            surplus: Surplus::with_cushion(START - 1),
            pcm: vec![0; LONGEST * usize::from(channels)],
            left: 0..0,
        })
    }

    /// Queues packet `sequence`, whose RTP timestamp is `timestamp`.
    pub fn push(&mut self, sequence: u16, timestamp: u32, opus: Vec<u8>) {
        self.insert(sequence, timestamp, opus);
    }

    /// Notes that packet `sequence` came but has nothing to play, so it
    /// isn't concealed as lost: senders' packets that end-to-end encryption
    /// drops, which can come many to a frame.
    pub fn skip(&mut self, sequence: u16, timestamp: u32) {
        self.insert(sequence, timestamp, Vec::new());
    }

    pub(crate) fn insert(&mut self, sequence: u16, timestamp: u32, opus: Vec<u8>) {
        if self.next.is_some_and(|next| before(sequence, next)) {
            return;
        }
        let at = self
            .waiting
            .iter()
            .rposition(|(waiting, _, _)| !before(sequence, *waiting))
            .map_or(0, |at| at + 1);
        if at > 0 && self.waiting[at - 1].0 == sequence {
            // A packet with something to play takes a skipped one's place.
            if self.waiting[at - 1].2.is_empty() {
                self.waiting[at - 1] = (sequence, timestamp, opus);
            }
            return;
        }
        self.waiting.insert(at, (sequence, timestamp, opus));
        // Skipped packets don't count, as they hold nothing to wait for,
        // but a run of them is bounded too. A stopped speaker stays
        // stopped: dropped packets piling up mustn't start it.
        while self.queued() > MOST || self.waiting.len() > MOST * 4 {
            self.waiting.pop_front();
            if self.next.is_some() {
                self.next = self.waiting.front().map(|(sequence, _, _)| *sequence);
            }
        }
    }

    /// Whether packet `sequence` comes after its turn to play passed.
    pub fn is_late(&self, sequence: u16) -> bool {
        self.next.is_some_and(|next| before(sequence, next))
    }

    /// The packets waiting with something to play.
    pub fn queued(&self) -> usize {
        self.waiting
            .iter()
            .filter(|(_, _, opus)| !opus.is_empty())
            .count()
    }

    /// Whether a dropped packet with `timestamp` held 20 ms of the sender's
    /// audio: it follows what played, and the next packet to play comes
    /// after it. Dropped packets that share a timestamp with a packet to
    /// play, or come in the same 20 ms as many do, held none.
    pub(crate) fn held_time(&self, timestamp: u32) -> bool {
        self.follows == Some(timestamp)
            && self
                .waiting
                .iter()
                .find(|(_, _, opus)| !opus.is_empty())
                .is_some_and(|(_, later, _)| (later.wrapping_sub(timestamp) as i32) > 0)
    }

    /// The next 20 ms, or nothing while waiting to start or once stopped.
    pub fn play(&mut self) -> Option<&[i16]> {
        if self.left.is_empty() {
            let samples = self.decode_next()?;
            self.left = 0..samples * self.channels;
        }
        let start = self.left.start;
        let end = self.left.end.min(start + FRAME * self.channels);
        self.left.start = end;
        Some(&self.pcm[start..end])
    }

    /// Decodes the next packet into `pcm`, or conceals a missing one, and
    /// says how many samples per channel it made.
    pub(crate) fn decode_next(&mut self) -> Option<usize> {
        let frame = FRAME * self.channels;
        let next = match self.next {
            Some(next) => next,
            None if self.queued() >= START => self.waiting.front()?.0,
            None => return None,
        };
        let mut next = next;
        loop {
            match self.waiting.front() {
                Some((sequence, _, _)) if before(*sequence, next) => {}
                // Dropped, but it held 20 ms of the sender's audio: that's
                // concealed in its place, as Discord's clients, which play
                // by timestamp, conceal it, rather than played from the next
                // packet early, which would leave the cushion short.
                Some((sequence, timestamp, opus))
                    if *sequence == next && opus.is_empty() && self.held_time(*timestamp) =>
                {
                    self.waiting.pop_front();
                    break;
                }
                // Skipped: the one after plays in its place.
                Some((sequence, _, opus)) if *sequence == next && opus.is_empty() => {
                    next = next.wrapping_add(1);
                }
                _ => break,
            }
            self.waiting.pop_front();
        }
        self.next = Some(next);
        let decoded = match self.waiting.front() {
            Some((sequence, _, _)) if *sequence == next => {
                self.missing = 0;
                let mut decoded = self.decode(next);
                if let Ok(samples) = decoded
                    && self.skips(samples)
                {
                    let skipped = self.pcm[..SPLICE * self.channels].to_vec();
                    decoded = self.decode(next.wrapping_add(1));
                    if decoded.is_ok() {
                        splice(&skipped, &mut self.pcm, self.channels);
                        self.skipped += 1;
                    }
                }
                decoded
            }
            waiting => {
                self.missing = self.missing.saturating_add(1);
                if self.missing >= GONE && waiting.is_none() {
                    // Stopped talking: wait for them to start again.
                    self.next = None;
                    self.follows = None;
                    self.missing = 0;
                    self.surplus = Surplus::with_cushion(START - 1);
                    return None;
                }
                let concealed = match waiting {
                    // Nothing after it has come either: it's late rather
                    // than lost, so it plays next. Each frame concealed so
                    // makes the queue a frame longer, as far as the packets'
                    // lateness, or the sender's slow clock, needs.
                    None => self.decoder.conceal(&mut self.pcm[..frame]),
                    // The next packet carries this one's forward error
                    // correction.
                    Some((sequence, _, opus))
                        if *sequence == next.wrapping_add(1) && !opus.is_empty() =>
                    {
                        self.next = Some(next.wrapping_add(1));
                        self.decoder.decode(opus, &mut self.pcm[..frame], true)
                    }
                    Some(_) => {
                        self.next = Some(next.wrapping_add(1));
                        self.decoder.conceal(&mut self.pcm[..frame])
                    }
                };
                if let Ok(samples) = concealed {
                    self.concealed += 1;
                    self.follows = self
                        .follows
                        .map(|follows| follows.wrapping_add(samples as u32));
                }
                concealed
            }
        };
        match decoded {
            Ok(samples) if samples > 0 => Some(samples),
            // A packet Opus can't read, or one that decodes to nothing,
            // is a missing frame like any other: Opus conceals 20 ms on from
            // the last frame that played, so the mix hears the sound carry on
            // rather than a hole where a word was. A stream's playout
            // conceals a broken frame the same way.
            decoded => {
                if let Err(error) = decoded {
                    tracing::debug!(%error, "a call's audio packet didn't decode");
                }
                match self.decoder.conceal(&mut self.pcm[..frame]) {
                    Ok(samples) => Some(samples),
                    Err(error) => {
                        tracing::debug!(%error, "couldn't conceal a call's audio frame");
                        None
                    }
                }
            }
        }
    }

    /// Decodes packet `sequence`, the first waiting, into `pcm`.
    pub(crate) fn decode(&mut self, sequence: u16) -> Result<usize> {
        let (_, timestamp, opus) = self.waiting.pop_front().expect("a waiting packet");
        self.next = Some(sequence.wrapping_add(1));
        let decoded = self.decoder.decode(&opus, &mut self.pcm, false);
        if let Ok(samples) = decoded {
            self.follows = Some(timestamp.wrapping_add(samples as u32));
        }
        if decoded.is_err() {
            tracing::debug!(
                sequence,
                length = opus.len(),
                head = ?&opus[..opus.len().min(12)],
                tail = ?&opus[opus.len().saturating_sub(4)..],
                "an undecodable call audio packet"
            );
        }
        decoded
    }

    /// Counts what waits after a packet was taken, beyond the 40 ms that
    /// waits once playing starts, and says whether to skip
    /// the frame it decoded to, `samples` long, for the one after.
    pub(crate) fn skips(&mut self, samples: usize) -> bool {
        self.surplus.note(self.queued());
        let following = self.next.is_some_and(|next| {
            self.waiting
                .front()
                .is_some_and(|(sequence, _, opus)| *sequence == next && !opus.is_empty())
        });
        // A long packet, as music bots send, would skip more than a frame.
        if !following || samples != FRAME {
            return false;
        }
        let played = &self.pcm[..samples * self.channels];
        self.surplus.skips(|| {
            let power = played
                .iter()
                .map(|sample| (f32::from(*sample) / 32768.0).powi(2))
                .sum::<f32>()
                / played.len() as f32;
            power < QUIET
        })
    }
}

#[cfg(test)]
mod tests;
