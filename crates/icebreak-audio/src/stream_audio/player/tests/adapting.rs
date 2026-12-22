//! How the player's delay follows the link and the machine: the player's own
//! turns, on speakers and a sender whose clock the test keeps, so nothing
//! waits.

use rand::{RngExt, SeedableRng, rngs::StdRng};

use super::*;
use crate::stream_audio::player::{
    Turns,
    pacing::{LONG, SHORT},
};

/// Speakers on a clock of their own: a write blocks, on that clock, while
/// more than the queue waits.
struct Device {
    now: Instant,
    /// When what's written runs out.
    end: Instant,
    queue: Duration,
    started: bool,
    /// Times it was written to after running out.
    dry: u32,
    /// How much longer than it should the next write takes, as when the
    /// sound server is held up.
    server_late: Duration,
}

impl Speakers for Device {
    fn write(&mut self, samples: &[i16]) {
        assert_eq!(samples.len(), FRAME);
        if self.started && self.end < self.now {
            self.dry += 1;
        }
        self.started = true;
        self.end = self.end.max(self.now) + TURN;
        if self.end - self.now > self.queue {
            self.now = self.end - self.queue;
        }
        self.now += std::mem::take(&mut self.server_late);
    }

    fn latency(&self) -> Option<Duration> {
        Some(self.end.saturating_duration_since(self.now))
    }

    fn resize(&mut self, queue: Duration) {
        self.queue = queue;
    }

    fn now(&self) -> Instant {
        self.now
    }
}

/// A sender's frames on their way, the player, and its speakers.
struct Session {
    began: Instant,
    device: Device,
    playout: Playout,
    turns: Turns,
    /// Each frame's arrival and number, latest first.
    coming: Vec<(Instant, usize)>,
    opus: Vec<Vec<u8>>,
    /// How far behind its capture each turn's sound was heard, in ms, with
    /// when it was written.
    lags: Vec<(Duration, i64)>,
}

/// What a stretch of a session did.
#[derive(Debug)]
struct Stretch {
    lag: i64,
    most: i64,
    /// Turns made up for a packet that wasn't there.
    made_up: u64,
}

fn random() -> StdRng {
    StdRng::seed_from_u64(7)
}

impl Session {
    /// A sender of `seconds` of sound at `amplitude`, whose frame `n` comes
    /// `delay(n)` after it was captured.
    fn new(seconds: u64, amplitude: f32, mut delay: impl FnMut(u64) -> Duration) -> Self {
        let mut encoder = music();
        // A second of it repeats: what matters is when it comes.
        let opus = (0..50)
            .map(|at| {
                let pcm: Vec<f32> = (0..FRAME)
                    .map(|sample| {
                        let when = (at * SAMPLES + sample / CHANNELS) as f32;
                        (when * 300.0 * std::f32::consts::TAU / RATE as f32).sin() * amplitude
                    })
                    .collect();
                let mut opus = vec![0; 4000];
                let length = encoder.encode_float(&pcm, &mut opus).unwrap();
                opus.truncate(length);
                opus
            })
            .collect();
        let began = Instant::now();
        let mut coming: Vec<(Instant, usize)> = (0..seconds as usize * 50)
            .map(|frame| {
                let captured = TURN * (frame as u32 + 1);
                (began + captured + delay(frame as u64), frame)
            })
            .collect();
        coming.sort_by(|a, b| b.cmp(a));
        let device = Device {
            now: began,
            end: began,
            queue: SHORT,
            started: false,
            dry: 0,
            server_late: Duration::ZERO,
        };
        Self {
            began,
            device,
            playout: Playout::new().unwrap(),
            turns: Turns::new(began),
            coming,
            opus,
            lags: Vec::new(),
        }
    }

    /// Runs until `until` into the session, the player's thread held up for
    /// `held_up(now)` before each turn.
    fn run_held_up(&mut self, until: Duration, mut held_up: impl FnMut(Duration) -> Duration) {
        let volume = Volume::new(1.0);
        while self.device.now < self.began + until {
            self.device.now += held_up(self.device.now - self.began);
            while let Some(&(arrives, frame)) = self.coming.last()
                && arrives <= self.device.now
            {
                self.coming.pop();
                let timestamp = (frame * SAMPLES) as u32;
                let opus = self.opus[frame % self.opus.len()].clone();
                self.playout.push(
                    sound(frame as u16, timestamp, 7, opus, arrives),
                    self.device.now,
                );
            }
            match self
                .turns
                .take(&mut self.playout, &mut self.device, &volume)
            {
                None => {
                    if let Some(expected) = self.playout.expected {
                        let captured =
                            self.began + Duration::from_micros(u64::from(expected) * 1_000 / 48);
                        let lag = self.device.end.saturating_duration_since(captured);
                        self.lags
                            .push((self.device.now - self.began, lag.as_millis() as i64));
                    }
                }
                Some(wait) => {
                    // As the player waits: for a frame, or a turn at most.
                    let mut until = self.device.now + wait.min(TURN);
                    if let Some(&(arrives, _)) = self.coming.last() {
                        until = until.min(arrives.max(self.device.now));
                    }
                    self.device.now = until.max(self.device.now + Duration::from_micros(10));
                }
            }
        }
    }

    fn run(&mut self, until: Duration) {
        self.run_held_up(until, |_| Duration::ZERO);
    }

    /// The mean and worst lag since `from`, and turns made up since `before`.
    fn since(&self, from: Duration, before: u64) -> Stretch {
        let lags: Vec<i64> = self
            .lags
            .iter()
            .filter(|(at, _)| *at >= from)
            .map(|(_, lag)| *lag)
            .collect();
        Stretch {
            lag: lags.iter().sum::<i64>() / lags.len().max(1) as i64,
            most: lags.iter().copied().max().unwrap_or(0),
            made_up: self.made_up() - before,
        }
    }

    fn made_up(&self) -> u64 {
        let counts = &self.playout.counts;
        counts.lost + counts.starved + counts.stretched
    }
}

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

#[test]
fn starts_low_and_stays_low_on_a_calm_link() {
    let mut session = Session::new(30, 0.5, |_| Duration::from_millis(1));
    session.run(seconds(2));
    let early = session.since(Duration::ZERO, 0);
    assert!(early.most <= 80, "{early:?}");
    session.run(seconds(29));
    let steady = session.since(seconds(2), session.made_up());
    assert!(steady.lag <= 60, "{steady:?}");
    assert!(session.made_up() <= 2, "{:?}", session.playout.counts);
    assert_eq!(session.turns.pacing.queue(), SHORT);
    assert_eq!(session.device.dry, 0);
}

#[test]
fn waits_as_long_as_the_links_jitter_needs_and_no_longer() {
    // The most the lag may settle at, for each jitter.
    for (jitter, most) in [(0, 60), (20, 80), (60, 130)] {
        let mut random = random();
        let mut session = Session::new(70, 0.5, move |_| {
            Duration::from_millis(random.random_range(0..=jitter))
        });
        session.run(seconds(30));
        let before = session.made_up();
        session.run(seconds(69));
        let settled = session.since(seconds(30), before);
        assert!(settled.lag <= most, "jitter {jitter}: {settled:?}");
        // Under 2% of the 1,950 turns are made up once it has settled.
        assert!(settled.made_up <= 39, "jitter {jitter}: {settled:?}");
        assert_eq!(session.device.dry, 0, "jitter {jitter}");
        assert_eq!(session.turns.pacing.queue(), SHORT, "jitter {jitter}");
    }
}

#[test]
fn gives_back_what_jitter_added_once_the_link_is_calm() {
    for amplitude in [0.0, 0.5] {
        let mut random = random();
        let mut session = Session::new(100, amplitude, move |frame| {
            let jitter = if frame < 500 { 60 } else { 0 };
            Duration::from_millis(random.random_range(0..=jitter))
        });
        session.run(seconds(10));
        let jittery = session.since(seconds(5), 0);
        session.run(seconds(99));
        let calm = session.since(seconds(90), 0);
        assert!(jittery.lag > 60, "at {amplitude}: {jittery:?}");
        assert!(calm.lag <= 65, "at {amplitude}: {calm:?}");
    }
}

#[test]
fn grows_the_speakers_queue_when_they_run_dry_and_shrinks_it_when_calm() {
    let mut session = Session::new(200, 0.0, |_| Duration::from_millis(1));
    // The player's thread is held up every two seconds, by longer than the
    // speakers can ever keep queued.
    let mut next = seconds(2);
    session.run_held_up(seconds(10), |now| {
        if now < next {
            return Duration::ZERO;
        }
        next += seconds(2);
        Duration::from_millis(130)
    });
    assert!(session.turns.pacing.underruns >= 3);
    assert_eq!(session.turns.pacing.queue(), LONG, "no longer than that");
    session.run(seconds(199));
    assert_eq!(session.turns.pacing.queue(), SHORT);
    let calm = session.since(seconds(190), 0);
    assert!(calm.lag <= 65, "{calm:?}");
}

#[test]
fn a_stall_leaves_no_lasting_delay() {
    for amplitude in [0.0, 0.5] {
        // Nothing comes for 700 ms from the fifth second, and then all of it
        // at once.
        let mut session = Session::new(70, amplitude, |frame| {
            let captured = frame * 20;
            Duration::from_millis(if (5_000..5_700).contains(&captured) {
                5_700 - captured
            } else {
                1
            })
        });
        session.run(seconds(8));
        assert!(session.playout.held() <= MOST_SAMPLES);
        session.run(seconds(69));
        let after = session.since(seconds(60), 0);
        assert!(after.lag <= 80, "at {amplitude}: {after:?}");
        assert!(
            after.made_up == session.made_up() && session.made_up() <= 12,
            "at {amplitude}: {:?}",
            session.playout.counts
        );
    }
}

#[test]
fn grows_the_speakers_queue_when_the_sound_server_is_late() {
    let mut session = Session::new(30, 0.5, |_| Duration::from_millis(1));
    session.run(seconds(5));
    for second in 6..12 {
        // One write waits 70 ms on a server that wasn't taking sound.
        session.device.server_late = Duration::from_millis(70);
        session.run(seconds(second));
    }
    assert!(session.turns.pacing.underruns >= 3);
    assert_eq!(session.turns.pacing.queue(), LONG);
}

#[test]
fn keeps_what_it_grew_by_while_the_player_keeps_being_held_up() {
    let mut session = Session::new(260, 0.0, |_| Duration::from_millis(1));
    // Held up for 70 ms every ten seconds.
    let mut next = seconds(2);
    let mut held_up = move |now| {
        if now < next {
            return Duration::ZERO;
        }
        next += seconds(10);
        Duration::from_millis(70)
    };
    session.run_held_up(seconds(60), &mut held_up);
    let early = session.device.dry;
    session.run_held_up(seconds(140), &mut held_up);
    // Of the eight hold-ups since, only those right after it tried a shorter
    // queue, 30 s after the last time they ran dry, leave the speakers dry.
    let more = session.device.dry - early;
    assert!(more <= 2, "{more} more after {early}");
    session.run(seconds(259));
    assert_eq!(session.turns.pacing.queue(), SHORT);
    let calm = session.since(seconds(250), 0);
    assert!(calm.lag <= 65, "{calm:?}");
}
