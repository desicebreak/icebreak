use super::*;

impl Media {
    /// Queues a received Opus packet for its speaker, hands a camera's
    /// packet on, and reads RTCP about this account's packets: their loss,
    /// and what the camera's viewers ask of it.
    pub(super) async fn receive(
        &mut self,
        connection: &mut Connection,
        datagram: &mut [u8],
    ) -> Result<()> {
        if rtp::is_rtcp(datagram) {
            if let Some(rtcp) = connection.transport.open(datagram, rtp::RTCP_CLEAR) {
                let ours = [connection.ssrc, connection.video];
                self.reported.learn(&self.stats, rtcp, &ours);
                if let Some(filming) = self.filming.as_mut() {
                    filming.feedback(connection, rtcp).await?;
                }
            }
            return Ok(());
        }
        let Some(clear) = rtp::rtp_clear_len(datagram) else {
            return Ok(());
        };
        let Some(plain) = connection.transport.open(datagram, clear) else {
            return Ok(());
        };
        let Some(packet) = rtp::parse(plain) else {
            return Ok(());
        };
        if packet.payload_type != rtp::OPUS {
            self.watching.receive(connection, &packet).await?;
            return Ok(());
        }
        // DAVE keys each sender's frames by who they are, which only the
        // voice gateway tells.
        let Some(&user) = self.users.get(&packet.ssrc) else {
            self.report_drop(
                packet.ssrc,
                "whose SSRC it is is unknown",
                &connection.dave,
                packet.payload,
            );
            return Ok(());
        };
        // Silence passes in the clear even while sealed audio fails.
        let sealed = packet.payload.ends_with(&[0xfa, 0xfa]);
        let Some(opus) = connection.dave.decrypt_opus(user, packet.payload) else {
            self.diagnostics.dave_dropped += 1;
            let reason = connection.dave.unreadable.take().unwrap_or_default();
            self.report_drop(packet.ssrc, &reason, &connection.dave, packet.payload);
            // Its sequence number carried nothing to play, as Discord's
            // client, which plays by timestamp, takes a frame its decryptor
            // drops, rather than a frame lost to conceal.
            if let Some(speaker) = self.speakers.get_mut(&packet.ssrc) {
                speaker.skip(packet.sequence, packet.timestamp);
            }
            return Ok(());
        };
        if sealed && let Some((reason, dropped)) = self.dropped.remove(&packet.ssrc) {
            tracing::info!(
                ssrc = packet.ssrc,
                user,
                reason,
                dropped,
                "hearing a speaker again in a call"
            );
        }
        let speaker = match self.speakers.entry(packet.ssrc) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => match Speaker::new(user) {
                Ok(speaker) => entry.insert(speaker),
                Err(error) => {
                    tracing::warn!(%error, "couldn't decode a speaker");
                    return Ok(());
                }
            },
        };
        speaker.user = user;
        speaker.push(packet.sequence, packet.timestamp, opus.into_owned());
        Ok(())
    }

    /// Plays everyone's next 20 ms, and forgets those long gone.
    pub(super) fn hear(&mut self, listener: &Arc<dyn Listener>) {
        let now = std::time::Instant::now();
        self.speakers
            .retain(|_, speaker| now.duration_since(speaker.heard) < FORGET);
        let voices: Vec<(u64, &[i16])> = self
            .speakers
            .values_mut()
            .filter_map(|speaker| Some((speaker.user, speaker.next()?)))
            .collect();
        match ducked(&voices, &self.priority) {
            Some(quieter) => {
                let quieter: Vec<(u64, &[i16])> = quieter
                    .iter()
                    .map(|(user, pcm)| (*user, &pcm[..]))
                    .collect();
                listener.tick(&quieter);
            }
            None => listener.tick(&voices),
        }
    }
}

/// `voices` with everyone but the priority speakers played quieter, while
/// a priority speaker talks; `None` while none does.
pub(super) fn ducked(
    voices: &[(u64, &[i16])],
    priority: &HashSet<u64>,
) -> Option<Vec<(u64, Vec<i16>)>> {
    voices
        .iter()
        .any(|(user, _)| priority.contains(user))
        .then(|| {
            voices
                .iter()
                .map(|&(user, pcm)| {
                    let pcm = if priority.contains(&user) {
                        pcm.to_vec()
                    } else {
                        pcm.iter()
                            .map(|&sample| (f32::from(sample) * DUCKED) as i16)
                            .collect()
                    };
                    (user, pcm)
                })
                .collect()
        })
}

/// One speaker's audio on its way to the mix: packets in order, waiting a
/// little for those that come late, and decoded one 20 ms frame a tick.
pub(super) struct Speaker {
    pub(super) user: u64,
    pub(super) decoder: opus::Decoder,
    /// Packets by sequence number, oldest first, with their RTP timestamps.
    /// An empty one is a packet end-to-end encryption dropped, which plays as
    /// nothing, unless it held 20 ms of its own.
    pub(super) waiting: VecDeque<(u16, u32, Vec<u8>)>,
    /// The sequence number to play next, while playing.
    pub(super) next: Option<u16>,
    /// The RTP timestamp that follows what played last: a dropped packet
    /// with it, before a packet to play with a later one, held that much of
    /// the sender's audio.
    pub(super) follows: Option<u32>,
    /// Packets missing in a row.
    pub(super) missing: u8,
    /// Frames skipped for the one after, and concealed, for the log.
    pub(super) skipped: u32,
    pub(super) concealed: u32,
    /// Whether the packets wait longer than their lateness needs, as a
    /// sender whose clock runs fast makes them.
    pub(super) surplus: Surplus,
    /// The last packet decoded, interleaved stereo: room for the longest an
    /// Opus packet can be, 120 ms. Voice comes in 20 ms packets, but music
    /// bots that pass a source's Opus through can send 40 or 60 ms ones.
    pub(super) pcm: Vec<i16>,
    /// What of `pcm` is still to play, 20 ms a tick.
    pub(super) left: std::ops::Range<usize>,
    pub(super) heard: std::time::Instant,
}

/// The most samples per channel an Opus packet decodes to: 120 ms.
pub(super) const LONGEST: usize = FRAME * 6;

/// Interleaved channels of received audio.
pub(super) const CHANNELS: usize = crate::voice::CHANNELS as usize;

/// Fades the start of a skipped frame, which carries on from what played
/// before it, into the start of the frame that plays instead.
pub(super) fn splice(skipped: &[i16], into: &mut [i16]) {
    for (at, (sample, old)) in into.iter_mut().zip(skipped).enumerate() {
        let weight = (at / CHANNELS) as f32 / SPLICE as f32;
        *sample = (f32::from(*old) * (1.0 - weight) + f32::from(*sample) * weight).round() as i16;
    }
}

/// Whether sequence number `a` comes before `b`, across wrapping.
pub(super) fn before(a: u16, b: u16) -> bool {
    a != b && b.wrapping_sub(a) < 0x8000
}

impl Speaker {
    pub(super) fn new(user: u64) -> Result<Self> {
        Ok(Self {
            user,
            decoder: opus::Decoder::new(crate::voice::CHANNELS)?,
            waiting: VecDeque::with_capacity(MOST + 1),
            next: None,
            follows: None,
            missing: 0,
            skipped: 0,
            concealed: 0,
            surplus: Surplus::with_cushion(START - 1),
            pcm: vec![0; LONGEST * usize::from(crate::voice::CHANNELS)],
            left: 0..0,
            heard: std::time::Instant::now(),
        })
    }

    pub(super) fn push(&mut self, sequence: u16, timestamp: u32, opus: Vec<u8>) {
        self.heard = std::time::Instant::now();
        self.insert(sequence, timestamp, opus);
    }

    /// Notes that packet `sequence` came but has nothing to play, so it
    /// isn't concealed as lost: senders' packets that end-to-end encryption
    /// drops, which can come many to a frame.
    pub(super) fn skip(&mut self, sequence: u16, timestamp: u32) {
        self.insert(sequence, timestamp, Vec::new());
    }

    pub(super) fn insert(&mut self, sequence: u16, timestamp: u32, opus: Vec<u8>) {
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

    /// The packets waiting with something to play.
    pub(super) fn queued(&self) -> usize {
        self.waiting
            .iter()
            .filter(|(_, _, opus)| !opus.is_empty())
            .count()
    }

    /// Whether a dropped packet with `timestamp` held 20 ms of the sender's
    /// audio: it follows what played, and the next packet to play comes
    /// after it. Dropped packets that share a timestamp with a packet to
    /// play, or come in the same 20 ms as many do, held none.
    pub(super) fn held_time(&self, timestamp: u32) -> bool {
        self.follows == Some(timestamp)
            && self
                .waiting
                .iter()
                .find(|(_, _, opus)| !opus.is_empty())
                .is_some_and(|(_, later, _)| (later.wrapping_sub(timestamp) as i32) > 0)
    }

    /// The next 20 ms, or nothing while waiting to start or once stopped.
    pub(super) fn next(&mut self) -> Option<&[i16]> {
        if self.left.is_empty() {
            let samples = self.decode_next()?;
            self.left = 0..samples * usize::from(crate::voice::CHANNELS);
        }
        let start = self.left.start;
        let end = self
            .left
            .end
            .min(start + FRAME * usize::from(crate::voice::CHANNELS));
        self.left.start = end;
        Some(&self.pcm[start..end])
    }

    /// Decodes the next packet into `pcm`, or conceals a missing one, and
    /// says how many samples per channel it made.
    pub(super) fn decode_next(&mut self) -> Option<usize> {
        let frame = FRAME * usize::from(crate::voice::CHANNELS);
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
                    let mut skipped = [0i16; SPLICE * CHANNELS];
                    skipped.copy_from_slice(&self.pcm[..SPLICE * CHANNELS]);
                    decoded = self.decode(next.wrapping_add(1));
                    if decoded.is_ok() {
                        splice(&skipped, &mut self.pcm);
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
            // A packet libopus can't read, or one that decodes to nothing,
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
    pub(super) fn decode(&mut self, sequence: u16) -> Result<usize> {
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
    pub(super) fn skips(&mut self, samples: usize) -> bool {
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
        let played = &self.pcm[..samples * usize::from(crate::voice::CHANNELS)];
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
