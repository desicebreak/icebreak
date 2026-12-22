//! A watched stream's sound: the playout that puts its frames in order and
//! makes up for the ones missing, and the thread that plays it.

use std::sync::mpsc;

use super::*;

/// Samples per channel in one 20 ms turn.
pub(crate) const SAMPLES: usize = FRAME / CHANNELS;
/// A decoded frame quieter than this, in mean square of full scale, can be
/// skipped unheard to keep the delay from growing: -40 dBFS.
pub(crate) const QUIET: f32 = 1e-4;

/// Whether sequence number `a` comes before `b`, across wrapping.
pub(crate) fn before(a: u16, b: u16) -> bool {
    a != b && b.wrapping_sub(a) < 0x8000
}

/// A player's turn: 20 ms of sound, then the next.
pub(crate) const TURN: Duration = Duration::from_millis(20);

// How long a watched stream's sound waits and how long it gives a packet
// that hasn't come. Starting points to tune on a real link, not guarantees:
// nothing has measured them against Discord's delivery yet.
/// A stream's sound starts once this many frames wait: 60 ms.
pub(crate) const START: usize = 3;
/// With a single frame, playing starts this long after it came.
pub(crate) const PRIME: Duration = Duration::from_millis(100);
/// Frames wait at most. Each takes the room of one Opus frame, so this is
/// what bounds memory, not delay: a music bot's packet can carry six turns.
pub(crate) const MOST: usize = 10;
/// Sound waits at most, in samples per channel: 200 ms, so a stall never
/// turns into lasting delay. Ten 20 ms frames are that much, but a music
/// bot's sixty-millisecond ones are three times it, and they'd wait just as
/// quietly: the time frames hold is what says when the queue is too long.
pub(crate) const MOST_SAMPLES: u32 = RATE / 1000 * 200;
/// A missing packet is waited for this long before its slot is concealed or
/// dropped: 60 ms.
pub(crate) const LATE: Duration = Duration::from_millis(60);
/// Packets missing in a row after which the sender has stopped: 100 ms.
/// Concealing stops there, and silence plays until sound comes again.
pub(crate) const GONE: u8 = 5;
/// A frame that waited in the queue longer than this came during a stall and
/// is dropped rather than played late: 300 ms.
pub(crate) const STALE: Duration = Duration::from_millis(300);
/// The furthest a frame's timestamp may fall from where the last played one
/// left the stream: a second, in samples. Beyond, the sender began again.
pub(crate) const JUMP: i32 = 48_000;
/// Printed at most this often: what waits, and how much of what came was
/// lost, trimmed, skipped or stopped short.
pub(crate) const LOG_EVERY: Duration = Duration::from_secs(5);

/// Plays a watched stream's sound until its Opus frames end or it's
/// dropped, on the speakers the call uses.
pub struct Player {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// What happened to a frame that came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Landing {
    InOrder,
    /// It filled a gap the playhead hadn't reached yet.
    Reordered,
    /// Its slot played already, or it waited in the queue through a stall.
    Late,
    /// The same packet twice.
    Duplicate,
    /// The sender began again: another SSRC, or a timestamp far off.
    Restart,
}

/// What made the sound a [`Turn::Play`] plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Played {
    /// A packet that came.
    Frame,
    /// Made up for a packet that didn't come: by the next packet's forward
    /// error correction, or by Opus's own concealment.
    Concealed,
    /// Nothing came for long enough: silence, rather than made-up sound.
    Silence,
}

/// What the player does with its next turn.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Writes `samples` per channel, starting `at` samples into
    /// [`Playout::pcm`]: a packet longer than a turn plays from further in on
    /// each of its turns, so what plays is the next 20 ms and not the first
    /// one again.
    Play {
        at: usize,
        samples: usize,
        of: Played,
    },
    /// Nothing can play yet: waits at most this long for real sound.
    Wait(Duration),
}

/// Why the playhead had no packet of its own to play.
#[derive(Clone, Copy)]
pub(crate) enum Missing {
    /// The sender's numbering skipped it while still sending: packet loss.
    Lost,
    /// Nothing waited at all: the playhead outran the sender, which stalled
    /// or whose clock runs slow. Sound comes next, just after its slot.
    Starved,
    /// It came, and Opus couldn't read it.
    Broken,
    /// The queue's bound dropped it before its turn: too much sound came for
    /// the time the queue may hold, which a sender running fast does.
    Trimmed,
}

/// What a stream's sound did, for the log. Loss and the several ways sound
/// goes unheard without being lost are separate, since a gap in a sender's
/// numbering and a queue it overruns mean opposite things.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    /// Frames that came, and how many of those played.
    pub(crate) came: u64,
    pub(crate) played: u64,
    /// Turns made up for a sequence number the sender skipped while still
    /// sending: packet loss, which a gap in its numbering is.
    pub(crate) lost: u64,
    /// Turns the playhead had nothing at all to play. A slow sender leaves
    /// these at intervals instead of skipping numbers, so for one this grows
    /// and `lost` doesn't.
    pub(crate) starved: u64,
    /// Turns made up for a packet that came and Opus couldn't read, which is
    /// a codec fault rather than the link's.
    pub(crate) broken: u64,
    /// Frames a bound dropped before their turn, for the room they took or
    /// the time they would have added to the delay. A sender running fast
    /// meets the bound with frames still coming; a lossy one meets it never.
    pub(crate) trimmed: u64,
    /// Frames that came after their slot had played, or waited through a
    /// stall: sound that was late, which a slow sender's is.
    pub(crate) late: u64,
    pub(crate) duplicate: u64,
    /// Frames dropped unheard for the room a queue had to spare: the drift a
    /// sender running fast adds, taken a turn at a time.
    pub(crate) skipped: u64,
    /// Times the sender began again.
    pub(crate) restarts: u64,
}

/// A watched stream's sound on its way to the speakers: frames in sequence
/// order, held a little for the ones that come late, played 20 ms a turn, and
/// concealed while a packet is missing. It's given its clock, so a test drives
/// it without waiting.
///
/// The frames it holds are network jitter buffering, separate from the ~100 ms
/// of device buffer [`LastingOutput`] keeps.
pub(crate) struct Playout {
    pub(crate) decoder: opus::Decoder,
    /// Frames in sequence order, oldest first, at most [`MOST`].
    pub(crate) waiting: VecDeque<ReceivedSound>,
    /// The sequence number to play next, while playing; none until primed.
    pub(crate) next: Option<u16>,
    /// The timestamp the next packet should hold, from the last one played.
    pub(crate) expected: Option<u32>,
    /// Where sound plays from `pcm`, for packets longer than 20 ms.
    pub(crate) left: std::ops::Range<usize>,
    /// Room for Opus's longest frame, 120 ms.
    pub(crate) pcm: Vec<i16>,
    /// The SSRC the frames came on; another is another stream, or a restart.
    pub(crate) ssrc: Option<u32>,
    /// When the first frame of a (re)start waited, and when the playhead
    /// first found its packet missing.
    pub(crate) prime: Option<Instant>,
    pub(crate) hold: Option<Instant>,
    /// Packets missing in a row.
    pub(crate) missing: u8,
    /// Samples per channel of the last frame decoded: a frame's timestamp says
    /// where it begins, not how long it plays, so what the queue holds counts
    /// the last one's length. Zero until one has decoded.
    pub(crate) packet: u32,
    /// The stretch of sequence numbers a bound emptied, first to last. The
    /// playhead conceals their slots at once rather than waiting [`LATE`] for
    /// sound it knows is gone, and can tell that trimming from the sender's
    /// loss.
    pub(crate) dropped: Option<(u16, u16)>,
    /// Frames taken a little faster than they play.
    pub(crate) surplus: Surplus,
    /// Where to say which sound is audible, so pictures can be placed
    /// against it.
    pub(crate) clocks: Option<Arc<StreamClocks>>,
    pub(crate) counts: Counts,
}

impl Player {
    /// Plays `sounds` on `speakers`, or the default output, at `volume`, while
    /// `hearing` is set: being deafened silences streams too. It tells
    /// `clocks` which sound is audible.
    pub fn start(
        sounds: mpsc::Receiver<ReceivedSound>,
        speakers: Option<String>,
        hearing: Arc<AtomicBool>,
        volume: Arc<Volume>,
        clocks: Arc<StreamClocks>,
    ) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = play(sounds, speakers, hearing, volume, clocks, stop.clone())?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Where a player's turns go: the speakers, which pace them, or, in a test,
/// whatever takes them in its hands instead.
pub(crate) trait Speakers {
    /// Takes one turn of interleaved samples, and takes as long to play it as
    /// a device would.
    fn write(&mut self, samples: &[i16]);

    /// How long until the last sample written is heard; `None` when nothing
    /// is.
    fn latency(&self) -> Option<Duration> {
        None
    }
}

impl Speakers for LastingOutput<i16> {
    fn write(&mut self, samples: &[i16]) {
        LastingOutput::write(self, samples);
    }

    fn latency(&self) -> Option<Duration> {
        LastingOutput::latency(self)
    }
}

fn play(
    sounds: mpsc::Receiver<ReceivedSound>,
    speakers: Option<String>,
    hearing: Arc<AtomicBool>,
    volume: Arc<Volume>,
    clocks: Arc<StreamClocks>,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<()>> {
    let (ready, started) = mpsc::sync_channel(1);
    let thread = std::thread::Builder::new()
        .name("icebreak-stream-player".into())
        .spawn(move || {
            // About 100 ms queued: the device's own buffer, which the
            // playout's priming and holding are separate from.
            let output = LastingOutput::<i16>::open(
                speakers.as_deref(),
                "Stream sound",
                RATE,
                CHANNELS as u16,
                Some(Duration::from_millis(100)),
            );
            let mut output = match output {
                Ok(output) => {
                    let _ = ready.send(Ok(()));
                    output
                }
                Err(error) => {
                    let _ = ready.send(Err(error.context("could not open the speakers")));
                    return;
                }
            };
            let mut playout = match Playout::new() {
                Ok(playout) => playout,
                Err(error) => {
                    tracing::warn!(%error, "could not start the Opus decoder");
                    return;
                }
            };
            playout.clocks = Some(clocks);
            turns(&sounds, &mut playout, &mut output, &hearing, &volume, &stop);
        })
        .context("could not start playing the stream's sound")?;
    started
        .recv()
        .context("the stream's sound stopped before it started")??;
    Ok(thread)
}

/// Plays the sound that comes on `sounds` into `output`, a turn at a time,
/// until `stop` or the sound ends. This is the player's turn of events, split
/// from [`play`] only so a test can run this same loop into speakers of its
/// own rather than a device's: every frame that comes is conserved, and every
/// turn it plays is written once.
pub(crate) fn turns(
    sounds: &mpsc::Receiver<ReceivedSound>,
    playout: &mut Playout,
    output: &mut impl Speakers,
    hearing: &AtomicBool,
    volume: &Volume,
    stop: &AtomicBool,
) {
    let mut logged = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        // What came since the last turn, without waiting for more.
        for frame in sounds.try_iter() {
            playout.push(frame, Instant::now());
        }
        if !hearing.load(Ordering::Relaxed) {
            // Deafened: nothing is decoded or written, and nothing waits to
            // play late once that ends. What comes is dropped, which is the
            // point of being deafened.
            playout.reset();
            if let Err(mpsc::RecvTimeoutError::Disconnected) = sounds.recv_timeout(TURN) {
                break;
            }
            continue;
        }
        match playout.next(Instant::now()) {
            Turn::Play { at, samples, of } => {
                // `turn` keeps the range inside `pcm`.
                let out = &mut playout.pcm[at..at + samples * CHANNELS];
                if of != Played::Silence {
                    scale(out, volume.get());
                }
                // The device paces the turn: this waits out the sound it
                // queued, or, with no device, as long as that sound would
                // have played.
                output.write(out);
                if of != Played::Silence && volume.get() > 0.0 {
                    playout.tell(|| output.latency());
                }
            }
            // At most a turn, so a stop or a deafen is seen soon.
            Turn::Wait(wait) => match sounds.recv_timeout(wait.min(TURN)) {
                // It was waited for, so it is sound that came: the queue was
                // empty because it was needed, and dropping it here would be
                // this player losing audio the network delivered on time.
                Ok(frame) => {
                    playout.push(frame, Instant::now());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
        }
        if logged.elapsed() >= LOG_EVERY {
            logged = Instant::now();
            // The queue's delay in milliseconds is against the 200
            // [`MOST_SAMPLES`] allows: a queue near it is a sender the playout
            // can't keep up with. Which counter grew says why: `lost` is the
            // link dropping packets, `trimmed` and `skipped` a sender running
            // fast, and `starved` one running slow, so a gap in a sender's
            // numbering is never read as a clock that disagrees.
            tracing::debug!(
                waiting = playout.waiting.len(),
                held_ms = u64::from(playout.held()) * 1_000 / u64::from(RATE),
                came = playout.counts.came,
                played = playout.counts.played,
                lost = playout.counts.lost,
                starved = playout.counts.starved,
                broken = playout.counts.broken,
                trimmed = playout.counts.trimmed,
                late = playout.counts.late,
                duplicate = playout.counts.duplicate,
                skipped = playout.counts.skipped,
                restarts = playout.counts.restarts,
                "stream sound played"
            );
        }
    }
}

mod playout;
#[cfg(test)]
mod tests;
