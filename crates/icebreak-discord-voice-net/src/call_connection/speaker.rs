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

/// One speaker in the call: who they are, when they were last heard, and
/// their audio's playout.
pub(super) struct Speaker {
    pub(super) user: u64,
    pub(super) heard: std::time::Instant,
    pub(super) playout: Playout,
}

impl Speaker {
    pub(super) fn new(user: u64) -> Result<Self> {
        Ok(Self {
            user,
            heard: std::time::Instant::now(),
            playout: Playout::new(crate::voice::CHANNELS)?,
        })
    }

    pub(super) fn push(&mut self, sequence: u16, timestamp: u32, opus: Vec<u8>) {
        self.heard = std::time::Instant::now();
        self.playout.push(sequence, timestamp, opus);
    }

    pub(super) fn skip(&mut self, sequence: u16, timestamp: u32) {
        self.playout.skip(sequence, timestamp);
    }

    pub(super) fn next(&mut self) -> Option<&[i16]> {
        self.playout.play()
    }
}
