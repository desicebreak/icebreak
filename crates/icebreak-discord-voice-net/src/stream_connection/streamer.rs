use super::*;

impl Streamer {
    pub(super) fn learn(&mut self, op: u64, data: &Value) {
        match op {
            // Video: the server puts the RTX SSRC in the matching stream.
            12 => {
                let ssrc = |value: &Value| {
                    value
                        .as_u64()
                        .and_then(|ssrc| u32::try_from(ssrc).ok())
                        .filter(|&ssrc| ssrc != 0)
                };
                let Some(video) = ssrc(&data["video_ssrc"]) else {
                    return;
                };
                let stream = data["streams"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|stream| ssrc(&stream["ssrc"]) == Some(video));
                self.rtx = stream
                    .and_then(|stream| ssrc(&stream["rtx_ssrc"]))
                    .or_else(|| ssrc(&data["rtx_ssrc"]))
                    .or_else(|| self.rtx.filter(|_| self.video == Some(video)));
                self.video = Some(video);
            }
            // Session update: the codec may change.
            14 => {
                if let Some(codec) = data["video_codec"].as_str().and_then(Codec::from_name) {
                    self.codec = Some(codec);
                }
            }
            _ => {}
        }
    }

    /// The codec of a packet, by its payload type or, from the streamer's
    /// video SSRC, by what Discord chose.
    pub(super) fn codec(&self, packet: &rtp::Packet<'_>) -> Option<Codec> {
        if Some(packet.ssrc) == self.rtx {
            return None;
        }
        Codec::from_payload_type(packet.payload_type).or_else(|| {
            (Some(packet.ssrc) == self.video)
                .then_some(self.codec)
                .flatten()
        })
    }
}

/// What a viewer's connection has received, logged while no picture
/// reaches the decoder so a stuck stream shows where it stops.
#[derive(Debug, Default)]
pub(super) struct Received {
    pub(super) packets: u64,
    pub(super) rtcp: u64,
    pub(super) unopened: u64,
    pub(super) unparsed: u64,
    /// Packets of a payload type that isn't the streamer's video.
    pub(super) other: u64,
    pub(super) video: u64,
    pub(super) frames: u64,
    pub(super) unreadable: u64,
    pub(super) decoded: u64,
    /// Opus frames of the stream's sound, and those that wouldn't decrypt.
    pub(super) sounds: u64,
    pub(super) unheard: u64,
    /// Packets on the RTX SSRC: resent video, and padding.
    pub(super) resent: u64,
    pub(super) padding: u64,
    /// Video packets that came out of order, those that came after they
    /// were asked for again, those that came too late or twice, and those
    /// never seen.
    pub(super) reordered: u64,
    pub(super) recovered: u64,
    pub(super) late: u64,
    pub(super) given_up: u64,
    /// Packets asked for again (NACK), and keyframes asked for (PLI).
    pub(super) asked: u64,
    pub(super) keyframe_requests: u64,
    /// Frames dropped because the decoder was behind.
    pub(super) behind: u64,
    /// The picture's bytes, as RTP payloads.
    pub(super) video_bytes: u64,
    /// Packets that carried a transport-wide sequence number (extension 5),
    /// and the feedback packets sent about them.
    pub(super) numbered: u64,
    pub(super) feedback: u64,
    /// The header extension ids packets carried, as bits.
    pub(super) extensions: u16,
    pub(super) payload_types: std::collections::BTreeSet<u8>,
    pub(super) ssrcs: std::collections::BTreeSet<u32>,
}

impl Received {
    pub(super) fn so_far(&self) -> ReceivedSoFar {
        ReceivedSoFar {
            video_packets: self.video,
            video_bytes: self.video_bytes,
            lost: self.given_up,
            repaired: self.recovered,
            keyframe_requests: self.keyframe_requests,
            unreadable: self.unreadable,
            behind: self.behind,
        }
    }
}

/// Whether a viewer sends transport-wide feedback: always, outside the tests
/// that measure one that doesn't.
pub(super) fn transport_feedback(shared: &Shared) -> bool {
    #[cfg(test)]
    if shared.no_feedback.load(Ordering::Relaxed) {
        return false;
    }
    let _ = shared;
    true
}

/// One SSRC's video on its way to frames.
pub(super) struct Video {
    pub(super) reorder: rtp::Reorder,
    pub(super) assembler: Assembler,
    /// Until the first whole frame, keep one possible earlier start.
    pub(super) earlier: Option<rtp::Held>,
    pub(super) started: bool,
    /// For receiver reports: the counts at the last one.
    pub(super) reported: (u32, u32),
    pub(super) orientation: Orientation,
}

impl Video {
    pub(super) fn new(codec: Codec) -> Self {
        Self {
            reorder: rtp::Reorder::default(),
            assembler: Assembler::new(codec),
            earlier: None,
            started: false,
            reported: (0, 0),
            orientation: Orientation::default(),
        }
    }

    pub(super) fn insert(
        &mut self,
        packet: rtp::Held,
        codec: Codec,
        resent: bool,
        now: std::time::Instant,
    ) -> rtp::Arrival {
        if resent && !self.reorder.can_repair(packet.sequence) {
            return rtp::Arrival::Late;
        }
        if !self.started {
            if packet.payload.is_empty() && self.reorder.counts().is_none() {
                return rtp::Arrival::Late;
            }
            // A stray first packet can put the entire stream behind the
            // delivery point. Two consecutive media packets before that
            // start confirm a new one. Keep the first fragment of the pair.
            if !packet.payload.is_empty() && self.reorder.before_start(packet.sequence) {
                let Some(first) = self
                    .earlier
                    .take()
                    .filter(|first| first.sequence.wrapping_add(1) == packet.sequence)
                else {
                    self.earlier = Some(packet);
                    return rtp::Arrival::Late;
                };
                *self = Self::new(codec);
                self.reorder.insert(first, now);
            }
        }
        if self.assembler.codec() != codec {
            self.assembler = Assembler::new(codec);
        }
        self.reorder.insert(packet, now)
    }

    pub(super) fn push(&mut self, packet: &rtp::Packet<'_>) -> rtp::Pushed {
        // CVO normally rides on the last packet of a frame. Absence means
        // keep the previous orientation; an explicit zero resets it.
        if let Some(orientation) = packet.orientation {
            self.orientation = orientation;
        }
        let pushed = self.assembler.push(packet);
        if !self.started && pushed.frame.is_some() {
            self.started = true;
            self.earlier = None;
        }
        pushed
    }
}
