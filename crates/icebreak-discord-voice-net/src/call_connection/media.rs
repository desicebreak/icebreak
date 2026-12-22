use super::*;

/// What a call offers: Opus, H264 for the camera both ways, and VP8 to
/// receive. An iOS build has no H264 codec, so it offers VP8 alone, to receive.
pub(super) fn codecs() -> Value {
    if cfg!(target_os = "ios") {
        return json!([
            {"name": "opus", "type": "audio", "priority": 1000, "payload_type": rtp::OPUS},
            {"name": "VP8", "type": "video", "priority": 1000, "payload_type": rtp::VP8,
             "rtx_payload_type": rtp::VP8_RTX, "encode": false, "decode": true},
        ]);
    }
    json!([
        {"name": "opus", "type": "audio", "priority": 1000, "payload_type": rtp::OPUS},
        {"name": "H264", "type": "video", "priority": 1000, "payload_type": rtp::H264,
         "rtx_payload_type": rtp::H264_RTX, "encode": true, "decode": true},
        {"name": "VP8", "type": "video", "priority": 2000, "payload_type": rtp::VP8,
         "rtx_payload_type": rtp::VP8_RTX, "encode": false, "decode": true},
    ])
}

/// The call's audio and video, kept across moves and reconnections.
pub(super) struct Media {
    pub(super) encoder: opus::Encoder,
    /// The bit rate and whether it's constant, as the encoder was last set.
    pub(super) encoding: (i32, bool),
    /// One frame of the microphone, in both channels, and its Opus packet.
    pub(super) pcm: Vec<f32>,
    pub(super) packet: Vec<u8>,
    /// The RTP packet the microphone's sound goes out in, which keeps its
    /// room from one frame to the next.
    pub(super) out: Vec<u8>,
    pub(super) sequence: u16,
    /// Goes on 20 ms every tick, sending or not, as a microphone's clock
    /// does. WebRTC's jitter buffer, which plays this account in Discord's
    /// clients, takes a pause the timestamps don't show for packets arriving
    /// that much late, raises its delay to match, and holds back the start of
    /// what comes after the pause.
    pub(super) timestamp: u32,
    /// Whether op 5 says this account is speaking, and the silent frames
    /// still to send since it stopped.
    pub(super) speaking: bool,
    pub(super) silent: u8,
    /// Ticks that sent nothing for lack of a whole frame of the microphone.
    pub(super) short: u32,
    /// Everyone else, by their audio SSRC, and whose each SSRC is.
    pub(super) speakers: HashMap<u32, Speaker>,
    pub(super) users: HashMap<u32, u64>,
    /// Who last said they speak as a priority speaker.
    pub(super) priority: HashSet<u64>,
    /// Why each SSRC's audio is being dropped and how many packets have
    /// gone, and whether the microphone was last sent end-to-end encrypted,
    /// as logged.
    pub(super) dropped: HashMap<u32, (String, u32)>,
    pub(super) encrypting: Option<bool>,
    /// This account's camera, while it films, and everyone else's.
    pub(super) filming: Option<call_video::Sending>,
    /// The camera stopped while the call was disconnected: a resumed
    /// connection still shows it until it hears so.
    pub(super) camera_stopped: bool,
    pub(super) watching: Receiving,
    /// How the connection is doing, for Icebreak to show, and what Discord's
    /// last receiver reports said about this account's packets.
    pub(super) stats: Arc<CallStats>,
    pub(super) reported: Reported,
    pub(super) diagnostics: Diagnostics,
    /// Who the voice server says is connected, for Icebreak to list.
    pub(super) connected: Arc<Connected>,
}

/// What a call's audio did over [`DIAGNOSE_EVERY`], for one line in the
/// log at debug level: counts the ticks add to, with no logging of their
/// own.
pub(super) struct Diagnostics {
    pub(super) since: std::time::Instant,
    /// Ticks that played the microphone, and of those, the ones with less
    /// than a frame of it waiting and with none, which send nothing.
    pub(super) mic_frames: u32,
    pub(super) mic_underfilled: u32,
    pub(super) mic_empty: u32,
    /// The fewest samples of the microphone that waited as a tick took a
    /// frame, and those its buffer dropped as too old.
    pub(super) mic_fewest: Option<usize>,
    pub(super) mic_dropped: u64,
    /// Ticks by how late they came, in [`LATE_STEP`]s, and the latest.
    pub(super) late: [u32; LATE_STEPS],
    pub(super) latest: Duration,
    /// The most datagrams a tick read before playing, and the longest that
    /// reading took.
    pub(super) batch_most: usize,
    pub(super) batch_longest: Duration,
    /// Audio packets DAVE dropped.
    pub(super) dave_dropped: u32,
}

impl Diagnostics {
    pub(super) fn new() -> Self {
        Self {
            since: std::time::Instant::now(),
            mic_frames: 0,
            mic_underfilled: 0,
            mic_empty: 0,
            mic_fewest: None,
            mic_dropped: 0,
            late: [0; LATE_STEPS],
            latest: Duration::ZERO,
            batch_most: 0,
            batch_longest: Duration::ZERO,
            dave_dropped: 0,
        }
    }

    /// A tick that played the microphone, with `waiting` samples of it.
    pub(super) fn microphone(&mut self, waiting: usize, dropped: u64) {
        self.mic_frames += 1;
        self.mic_underfilled += u32::from(waiting > 0 && waiting < FRAME);
        self.mic_empty += u32::from(waiting == 0);
        self.mic_fewest = Some(
            self.mic_fewest
                .map_or(waiting, |fewest| fewest.min(waiting)),
        );
        self.mic_dropped += dropped;
    }

    pub(super) fn tick(&mut self, late: Duration) {
        let step = (late.as_micros() as u64 / LATE_STEP).min(LATE_STEPS as u64 - 1);
        self.late[step as usize] += 1;
        self.latest = self.latest.max(late);
    }

    pub(super) fn read(&mut self, datagrams: usize, took: Duration) {
        self.batch_most = self.batch_most.max(datagrams);
        self.batch_longest = self.batch_longest.max(took);
    }

    /// How late 99 ticks in 100 came at most, to a step.
    pub(super) fn late_p99(&self) -> Duration {
        let ticks: u32 = self.late.iter().sum();
        let mut counted = 0;
        for (step, count) in self.late.iter().enumerate() {
            counted += count;
            if counted * 100 >= ticks * 99 {
                return Duration::from_micros((step as u64 + 1) * LATE_STEP);
            }
        }
        Duration::ZERO
    }

    /// Logs what was counted since the last time, with what the speakers
    /// counted, and starts again.
    pub(super) fn log(&mut self, speakers: &mut HashMap<u32, Speaker>) {
        let (mut skipped, mut concealed) = (0, 0);
        for speaker in speakers.values_mut() {
            skipped += std::mem::take(&mut speaker.playout.skipped);
            concealed += std::mem::take(&mut speaker.playout.concealed);
        }
        tracing::debug!(
            ticks = self.late.iter().sum::<u32>(),
            mic_frames = self.mic_frames,
            mic_underfilled = self.mic_underfilled,
            mic_empty = self.mic_empty,
            mic_fewest = self.mic_fewest,
            mic_dropped = self.mic_dropped,
            late_p99_us = self.late_p99().as_micros() as u64,
            late_most_us = self.latest.as_micros() as u64,
            batch_most = self.batch_most,
            batch_longest_us = self.batch_longest.as_micros() as u64,
            speakers = speakers.len(),
            skipped,
            concealed,
            dave_dropped = self.dave_dropped,
            "the call's audio over the last 5 s"
        );
        *self = Self::new();
    }
}
