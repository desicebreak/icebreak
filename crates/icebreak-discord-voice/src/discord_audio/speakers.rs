use super::*;

/// Frames waiting for the speakers; more than this and new ones are dropped.
pub(super) const QUEUE: usize = 4;
/// What the speakers keep queued: three frames.
pub(super) const SPEAKER_QUEUE: Duration = Duration::from_millis(60);
/// Roughly how late the microphone hears what the speakers played.
pub(super) const ECHO_DELAY_MS: i32 = 60;
/// Capture works in WebRTC's 10 ms blocks, which are the suppressors'
/// frames too.
pub(super) const BLOCK: usize = SAMPLE_RATE as usize / 100;
const _: () = assert!(BLOCK == icebreak_audio::noise::BLOCK);
/// How long a block of the microphone lasts.
pub(super) const BLOCK_TIME: Duration = Duration::from_millis(10);
/// The microphone has fallen behind once this much waits to be processed:
/// past what a device's larger packets or a thread waking late leave.
pub(super) const BEHIND: Duration = Duration::from_millis(40);

/// Keeps the microphone's processing up with the microphone. Each block
/// should take no longer than the 10 ms it lasts; when a busy machine holds
/// the thread up, audio waits in the microphone's buffer, and once
/// [`BEHIND`] waits, the suppressor runs lightly until it's caught up.
/// Waiting longer, the buffer overflows and the call has nothing to send,
/// which others hear as a robotic voice; a few blocks passed with their
/// noise matter less.
#[derive(Default)]
pub(super) struct Pace {
    /// About how much waits in the microphone's buffer.
    pub(super) waiting: Duration,
    pub(super) behind: bool,
    /// Times it fell behind, blocks run lightly in all, and the most that
    /// waited since it last fell behind, for the log.
    pub(super) times: u32,
    pub(super) light: u32,
    pub(super) most: Duration,
}

impl Pace {
    /// Takes how long a block's read waited and how long its processing
    /// took, and says whether the next block runs lightly. A read that waits
    /// found the buffer empty; one that doesn't took what had waited, and
    /// meanwhile the microphone went on.
    pub(super) fn note(&mut self, read: Duration, took: Duration) -> bool {
        self.waiting = if read >= Duration::from_millis(1) {
            took
        } else {
            (self.waiting + read + took).saturating_sub(BLOCK_TIME)
        };
        if !self.behind && self.waiting >= BEHIND {
            self.behind = true;
            self.times += 1;
            self.most = self.waiting;
            tracing::debug!(
                times = self.times,
                waiting_ms = self.waiting.as_millis() as u64,
                "the Discord microphone fell behind; suppressing noise lightly until it catches up"
            );
        } else if self.behind && self.waiting < BLOCK_TIME {
            self.behind = false;
            tracing::debug!(
                times = self.times,
                light_blocks = self.light,
                most_ms = self.most.as_millis() as u64,
                "the Discord microphone caught up"
            );
        }
        if self.behind {
            self.most = self.most.max(self.waiting);
            self.light += 1;
        }
        self.behind
    }
}

/// Opens the speakers and returns them with the queue that feeds them.
/// Every played frame also goes to `reverse` for echo cancellation.
pub fn speakers(
    speaker: Option<&str>,
    reverse: SyncSender<Vec<i16>>,
) -> Result<(Speakers, SyncSender<Vec<i16>>)> {
    let speaker = speaker.map(str::to_owned);
    let (frames, queue) = mpsc::sync_channel::<Vec<i16>>(QUEUE);
    let (opened, result) = mpsc::sync_channel(1);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    thread::Builder::new()
        .name("icebreak-discord-out".into())
        .spawn(move || {
            icebreak_audio::audio_io::raise_thread_priority("speakers");
            // Speakers that go away, such as Bluetooth headphones, open
            // again when they come back.
            let stream = LastingOutput::<i16>::open(
                speaker.as_deref(),
                "Discord voice",
                SAMPLE_RATE,
                CHANNELS,
                Some(SPEAKER_QUEUE),
            );
            let mut stream = match stream {
                Ok(stream) => {
                    let _ = opened.send(Ok(()));
                    stream
                }
                Err(error) => {
                    let _ = opened.send(Err(error));
                    return;
                }
            };
            // The call's ticks run on the system's clock and the speakers
            // on their own, so frames come a little faster or slower than
            // they play: 50 ppm adds 90 ms in half an hour. What came while
            // the last frame was written waits here, and a quiet frame goes
            // while more wait than the ticks' unevenness needs.
            let mut waiting = VecDeque::with_capacity(QUEUE + 1);
            let mut surplus = Surplus::default();
            while !stopped.load(Ordering::Relaxed) {
                while let Ok(frame) = queue.try_recv() {
                    waiting.push_back(frame);
                    if waiting.len() > QUEUE
                        && let Some(oldest) = waiting.pop_front()
                    {
                        recycle(oldest);
                    }
                }
                let frame = match waiting.pop_front() {
                    Some(frame) => frame,
                    None => match queue.recv_timeout(Duration::from_millis(100)) {
                        Ok(frame) => frame,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => break,
                    },
                };
                surplus.note(waiting.len());
                if surplus.skips(|| decibels(&frame) < SPEAKING_FLOOR) {
                    recycle(frame);
                    continue;
                }
                stream.write(&frame);
                if let Err(TrySendError::Full(frame) | TrySendError::Disconnected(frame)) =
                    reverse.try_send(frame)
                {
                    recycle(frame);
                }
            }
            stream.drain();
        })
        .context("could not start Discord speakers")?;
    result
        .recv_timeout(Duration::from_secs(5))
        .map_err(|_| anyhow!("The speakers didn't open in time."))?
        .context("Could not open your speakers. Choose another device.")?;
    Ok((Speakers { stop }, frames))
}
