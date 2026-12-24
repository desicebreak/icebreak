//! Streams that outlast their device, for calls: Bluetooth headphones that
//! drop out and come back, or a default device the system changes. When a
//! write or read fails, the stream opens again on its device, or on the
//! default while that's gone; every [`LOOK`] it also sees whether it's on the
//! endpoint it would open now, and moves there if not, so it goes back to
//! the chosen device once that returns, and follows the default on Windows,
//! whose streams stay where they opened. A microphone opens again too once
//! [`super::set_windows_effects`] changes. While no device opens at all, the
//! stream keeps time with silence.

use std::{
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::Result;

use super::{Input, Output, Sample, windows_effects};

/// How often a stream sees whether it's on the endpoint it should be.
const LOOK: Duration = Duration::from_secs(2);
/// How soon to try again while no device opens.
const RETRY: Duration = Duration::from_millis(500);

type Open<T> = Box<dyn Fn(Option<&str>) -> Result<T> + Send>;
/// [`super::endpoint`], or a test's stand-in.
type Endpoint = fn(Option<&str>, bool) -> String;

struct WatcherShared {
    /// Incremented whenever the probed endpoint string changes.
    generation: AtomicU64,
    state: Mutex<WatcherState>,
    wake: Condvar,
}

struct WatcherState {
    endpoint: String,
    stop: bool,
    #[cfg(test)]
    probe_requested: u64,
    #[cfg(test)]
    probe_completed: u64,
}

/// Polls [`Endpoint`] on a background thread so RT audio threads never block on
/// PulseAudio IPC, WASAPI COM, or device enumeration.
struct Watcher {
    shared: Arc<WatcherShared>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    fn start(device: Option<String>, output: bool, endpoint: Endpoint, initial: String) -> Self {
        let shared = Arc::new(WatcherShared {
            generation: AtomicU64::new(0),
            state: Mutex::new(WatcherState {
                endpoint: initial,
                stop: false,
                #[cfg(test)]
                probe_requested: 0,
                #[cfg(test)]
                probe_completed: 0,
            }),
            wake: Condvar::new(),
        });
        let bg = shared.clone();
        let thread = std::thread::Builder::new()
            .name("icebreak-audio-watch".into())
            .spawn(move || {
                loop {
                    #[cfg(test)]
                    let target_probe;
                    {
                        let mut state = bg.state.lock().unwrap_or_else(|p| p.into_inner());
                        #[cfg(test)]
                        let wait = !state.stop && state.probe_requested == state.probe_completed;
                        #[cfg(not(test))]
                        let wait = !state.stop;
                        if wait {
                            let (guard, _) = bg
                                .wake
                                .wait_timeout(state, LOOK)
                                .unwrap_or_else(|p| p.into_inner());
                            state = guard;
                        }
                        if state.stop {
                            break;
                        }
                        #[cfg(test)]
                        {
                            target_probe = state.probe_requested;
                        }
                    }
                    let probed = (endpoint)(device.as_deref(), output);
                    let mut state = bg.state.lock().unwrap_or_else(|p| p.into_inner());
                    if probed != state.endpoint {
                        state.endpoint = probed;
                        bg.generation.fetch_add(1, Ordering::Release);
                    }
                    #[cfg(test)]
                    if state.probe_completed < target_probe {
                        state.probe_completed = target_probe;
                        bg.wake.notify_all();
                    }
                }
            })
            .ok();
        Self { shared, thread }
    }

    fn generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Acquire)
    }

    fn snapshot(&self) -> (u64, String) {
        let state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        (
            self.shared.generation.load(Ordering::Acquire),
            state.endpoint.clone(),
        )
    }

    fn sync_endpoint(&self, endpoint: String) -> u64 {
        let mut state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        state.endpoint = endpoint;
        self.shared.generation.load(Ordering::Acquire)
    }

    fn sync_endpoint_if_unchanged(&self, expected_generation: u64, endpoint: String) {
        let mut state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        if self.shared.generation.load(Ordering::Acquire) == expected_generation {
            state.endpoint = endpoint;
        }
    }

    #[cfg(test)]
    fn probe_now(&self) {
        if self.thread.is_none() {
            return;
        }
        let mut state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
        state.probe_requested += 1;
        let target = state.probe_requested;
        self.shared.wake.notify_all();
        while state.probe_completed < target && !state.stop {
            state = self
                .shared
                .wake
                .wait(state)
                .unwrap_or_else(|p| p.into_inner());
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        {
            let mut state = self.shared.state.lock().unwrap_or_else(|p| p.into_inner());
            state.stop = true;
        }
        self.shared.wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A stream, the device it's for, and the endpoint it's on.
struct Lasting<T> {
    device: Option<String>,
    output: bool,
    name: &'static str,
    open: Open<T>,
    endpoint: Endpoint,
    stream: Option<T>,
    /// As `endpoint` names it.
    on: String,
    /// Whether a microphone opened with Windows' effects.
    effects: bool,
    /// When to retry opening while no device is open.
    look: Instant,
    /// Background endpoint watcher and the last generation observed.
    watcher: Watcher,
    seen_generation: u64,
}

impl<T> Lasting<T> {
    fn open(
        device: Option<&str>,
        output: bool,
        name: &'static str,
        open: Open<T>,
        endpoint: Endpoint,
    ) -> Result<Self> {
        let should = endpoint(device, output);
        let owned_device = device.map(str::to_owned);
        let (stream, on) = Self::open_once(
            owned_device.as_deref(),
            output,
            name,
            &open,
            endpoint,
            should,
        )?;
        let effects = !output && windows_effects();
        let watcher = Watcher::start(owned_device.clone(), output, endpoint, on.clone());
        Ok(Self {
            device: owned_device,
            output,
            name,
            open,
            endpoint,
            stream: Some(stream),
            on,
            effects,
            look: Instant::now() + LOOK,
            watcher,
            seen_generation: 0,
        })
    }

    fn open_once(
        device: Option<&str>,
        output: bool,
        name: &'static str,
        open: &Open<T>,
        endpoint: Endpoint,
        should: String,
    ) -> Result<(T, String)> {
        match (open)(device) {
            Ok(stream) => Ok((stream, should)),
            Err(error) if device.is_some() => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    stream = name,
                    "using the default device"
                );
                Ok(((open)(None)?, (endpoint)(None, output)))
            }
            Err(error) => Err(error),
        }
    }

    /// Opens the device, or the default if it won't, for a stream that
    /// should be on `should`.
    fn reopen(&mut self, should: String) -> Result<()> {
        // Let go of the old one first: some devices take one stream at a time.
        self.stream = None;
        let (stream, on) = Self::open_once(
            self.device.as_deref(),
            self.output,
            self.name,
            &self.open,
            self.endpoint,
            should,
        )?;
        self.stream = Some(stream);
        self.on = on;
        self.effects = self.effects_wanted();
        Ok(())
    }

    /// The stream to use now, after opening it again if it's gone or on
    /// another endpoint than it should be; none while no device opens.
    fn stream(&mut self) -> Option<&mut T> {
        let generation = self.watcher.generation();
        let effects_changed = self.effects != self.effects_wanted();
        let retry_due = self.stream.is_none() && Instant::now() >= self.look;
        if generation != self.seen_generation || effects_changed || retry_due {
            let (seen, should) = if retry_due {
                let probed = (self.endpoint)(self.device.as_deref(), self.output);
                let seen = self.watcher.sync_endpoint(probed.clone());
                (seen, probed)
            } else {
                self.watcher.snapshot()
            };
            self.seen_generation = seen;
            if self.stream.is_none() || should != self.on || effects_changed {
                let expected = should.clone();
                match self.reopen(should) {
                    Ok(()) => {
                        tracing::info!(stream = self.name, "device opened again");
                        if self.on != expected {
                            // Fell back to default while requested device failed:
                            // track `self.on` so the watcher triggers a retry when
                            // the requested device's endpoint comes back.
                            self.watcher
                                .sync_endpoint_if_unchanged(seen, self.on.clone());
                        }
                    }
                    Err(error) => tracing::debug!(
                        error = format!("{error:#}"),
                        stream = self.name,
                        "no device opens yet"
                    ),
                }
            }
            if self.stream.is_none() {
                self.look = Instant::now() + RETRY;
            }
        }
        self.stream.as_mut()
    }

    /// Whether the stream should be open with Windows' effects: only a
    /// microphone has a choice.
    fn effects_wanted(&self) -> bool {
        !self.output && windows_effects()
    }

    /// The stream failed: it opens again at the next use.
    fn lost(&mut self, error: &anyhow::Error) {
        tracing::warn!(
            error = format!("{error:#}"),
            stream = self.name,
            "device stopped; opening it again"
        );
        self.stream = None;
        self.look = Instant::now();
    }
}

/// How long `samples` of interleaved `channels` at `rate` take to play.
fn length(samples: usize, channels: u16, rate: u32) -> Duration {
    Duration::from_secs_f64(samples as f64 / f64::from(channels) / f64::from(rate))
}

/// Speakers that outlast their device; see the [module](self).
pub struct LastingOutput<S: Sample> {
    lasting: Lasting<Output<S>>,
    channels: u16,
    rate: u32,
    /// What adjustable speakers keep queued, in microseconds, which they
    /// open with again.
    queue: Arc<AtomicU64>,
}

impl<S: Sample> LastingOutput<S> {
    /// As [`Output::open_or_default`]: fails only if neither the speakers
    /// nor the default open.
    pub fn open(
        speaker: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        queue: Option<Duration>,
    ) -> Result<Self> {
        let open = move |speaker: Option<&str>| Output::open(speaker, name, rate, channels, queue);
        Ok(Self {
            lasting: Lasting::open(speaker, true, name, Box::new(open), super::endpoint)?,
            channels,
            rate,
            queue: Arc::default(),
        })
    }

    /// As [`LastingOutput::open`] keeping `queue`, which
    /// [`LastingOutput::resize`] changes while it plays, up to `most`.
    #[cfg_attr(
        not(feature = "discord"),
        allow(dead_code, reason = "only Discord uses it")
    )]
    pub fn open_adjustable(
        speaker: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        queue: Duration,
        most: Duration,
    ) -> Result<Self> {
        let kept = Arc::new(AtomicU64::new(queue.as_micros() as u64));
        let asked = kept.clone();
        let open = move |speaker: Option<&str>| {
            let queue = Duration::from_micros(asked.load(Ordering::Relaxed));
            Output::open_adjustable(speaker, name, rate, channels, queue, most)
        };
        Ok(Self {
            lasting: Lasting::open(speaker, true, name, Box::new(open), super::endpoint)?,
            channels,
            rate,
            queue: kept,
        })
    }

    /// Changes what adjustable speakers keep queued, as [`Output::resize`].
    #[cfg_attr(
        not(feature = "discord"),
        allow(dead_code, reason = "only Discord uses it")
    )]
    pub fn resize(&mut self, queue: Duration) {
        self.queue
            .store(queue.as_micros() as u64, Ordering::Relaxed);
        if let Some(stream) = self.lasting.stream.as_mut()
            && let Err(error) = stream.resize(queue)
        {
            self.lasting.lost(&error);
        }
    }

    /// Queues interleaved samples to play, as [`Output::write`]; while no
    /// speakers open, waits as long as they'd have played instead.
    pub fn write(&mut self, samples: &[S]) {
        match self.lasting.stream() {
            Some(stream) => {
                if let Err(error) = stream.write(samples) {
                    self.lasting.lost(&error);
                }
            }
            None => std::thread::sleep(length(samples.len(), self.channels, self.rate)),
        }
    }

    /// How long until what's written now is heard, as [`Output::latency`];
    /// `None` while no speakers are open.
    #[cfg_attr(
        not(feature = "discord"),
        allow(dead_code, reason = "only Discord uses it")
    )]
    pub fn latency(&self) -> Option<Duration> {
        self.lasting.stream.as_ref().map(Output::latency)
    }

    /// Waits until everything queued has played.
    pub fn drain(&mut self) {
        if let Some(stream) = self.lasting.stream.as_mut() {
            let _ = stream.drain();
        }
    }
}

/// A microphone that outlasts its device; see the [module](self).
pub struct LastingInput<S: Sample> {
    lasting: Lasting<Input<S>>,
    channels: u16,
    rate: u32,
}

impl<S: Sample> LastingInput<S> {
    /// As [`Input::open`], or the default microphone if that won't open.
    pub fn open(
        microphone: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        fragment: Duration,
    ) -> Result<Self> {
        let open =
            move |microphone: Option<&str>| Input::open(microphone, name, rate, channels, fragment);
        Ok(Self {
            lasting: Lasting::open(microphone, false, name, Box::new(open), super::endpoint)?,
            channels,
            rate,
        })
    }

    /// Fills `samples` with what the microphone hears next, as
    /// [`Input::read`]; with silence, as slowly as it would come, while no
    /// microphone opens.
    pub fn read(&mut self, samples: &mut [S]) {
        if let Some(stream) = self.lasting.stream() {
            match stream.read(samples) {
                Ok(()) => return,
                Err(error) => self.lasting.lost(&error),
            }
        }
        samples.fill(S::default());
        std::thread::sleep(length(samples.len(), self.channels, self.rate));
    }
}

#[cfg(test)]
mod tests {
    use anyhow::bail;

    use super::*;

    /// The devices connected, as the test's sound server has them: the
    /// headphones and the speakers, which are the default.
    static CONNECTED: Mutex<Vec<&str>> = Mutex::new(Vec::new());

    fn connected(device: &str) -> bool {
        CONNECTED.lock().unwrap().contains(&device)
    }

    /// The headphones while they're connected, each time anew, as
    /// PulseAudio numbers them; the default speakers otherwise.
    fn endpoint(device: Option<&str>, _: bool) -> String {
        match device {
            Some(device) if connected(device) => {
                format!("{device}#{}", CONNECTED.lock().unwrap().len())
            }
            _ => "speakers".into(),
        }
    }

    /// A stream opened on a device, or on the default speakers.
    fn open(device: Option<&str>) -> Result<&'static str> {
        match device {
            Some("headphones") if connected("headphones") => Ok("headphones"),
            Some(device) => bail!("{device} aren't connected"),
            None if connected("speakers") => Ok("speakers"),
            None => bail!("no speakers"),
        }
    }

    fn look_now(lasting: &mut Lasting<&'static str>) -> Option<&'static str> {
        lasting.watcher.probe_now();
        lasting.look = Instant::now();
        lasting.stream().copied()
    }

    #[test]
    fn follows_headphones_away_and_back() {
        *CONNECTED.lock().unwrap() = vec!["speakers", "headphones"];
        let mut lasting =
            Lasting::open(Some("headphones"), true, "Test", Box::new(open), endpoint).unwrap();
        assert_eq!(lasting.stream().copied(), Some("headphones"));
        // They go away: the stream fails, and plays on the default meanwhile.
        CONNECTED
            .lock()
            .unwrap()
            .retain(|device| *device != "headphones");
        lasting.lost(&anyhow::anyhow!("gone"));
        assert_eq!(lasting.stream().copied(), Some("speakers"));
        // They come back, and the stream goes back to them.
        CONNECTED.lock().unwrap().push("headphones");
        assert_eq!(look_now(&mut lasting), Some("headphones"));
        // A server that moved the stream rather than failing it, as
        // PulseAudio does, numbers them anew when they return.
        CONNECTED.lock().unwrap().push("other");
        assert_eq!(look_now(&mut lasting), Some("headphones"), "opened again");
        assert_eq!(lasting.on, "headphones#3");
        // With nothing at all, there's no stream, and it tries again later.
        CONNECTED.lock().unwrap().clear();
        lasting.lost(&anyhow::anyhow!("gone"));
        assert_eq!(lasting.stream().copied(), None);
        assert!(lasting.look > Instant::now(), "waits before trying again");
    }

    #[test]
    fn a_microphone_opens_again_as_windows_effects_change() {
        static OPENED: Mutex<u32> = Mutex::new(0);
        let open = |_: Option<&str>| {
            *OPENED.lock().unwrap() += 1;
            Ok("microphone")
        };
        let endpoint = |_: Option<&str>, _: bool| String::from("microphone");
        let mut microphone = Lasting::open(None, false, "Test", Box::new(open), endpoint).unwrap();
        let mut speakers = Lasting::open(None, true, "Test", Box::new(open), endpoint).unwrap();
        look_now(&mut microphone);
        look_now(&mut speakers);
        assert_eq!(*OPENED.lock().unwrap(), 2, "nothing changed");
        super::super::set_windows_effects(true);
        look_now(&mut microphone);
        look_now(&mut speakers);
        super::super::set_windows_effects(false);
        assert_eq!(*OPENED.lock().unwrap(), 3, "only the microphone");
        assert!(microphone.effects);
    }

    #[test]
    fn silence_takes_as_long_as_the_samples_would() {
        assert_eq!(length(4_800, 2, 48_000), Duration::from_millis(50));
        assert_eq!(length(480, 1, 48_000), Duration::from_millis(10));
    }
}
