//! Icebreak's own sound on this machine, outside LiveKit's calls: Discord voice,
//! the input meter, ringing, Icebreak's sounds, and a stream's or a video's sound.
//! A device is named by its id from [`icebreak_model::voice::State`], as [`listing`] lists
//! it, and `None` is the system's default. Streams block on the caller's own
//! thread: [`Input::read`] waits for the microphone, and [`Output::write`] for
//! room in the speakers' queue. Samples go to the system as they are, with no
//! copy of their own.
//!
//! cpal carries it on Linux, macOS, iOS and Android ([`portable`]): on Linux
//! through PulseAudio, or PipeWire's PulseAudio server. Windows goes through
//! WASAPI first ([`wasapi`]), for its raw-mode microphone, and Linux falls
//! back on libpulse ([`pulse`]) where cpal can't open a device. What only the
//! system can do stays in the platform module: raising threads' priority,
//! and hearing other applications. Tests use no device at all; see
//! [`silence_audio`].

use std::{
    marker::PhantomData,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
#[cfg(feature = "discord")]
use std::{sync::Arc, thread::JoinHandle};

use anyhow::Result;

#[cfg(target_os = "linux")]
mod pulse;
#[cfg(target_os = "linux")]
use pulse as platform;
#[cfg(target_os = "linux")]
#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "only Discord uses it")
)]
mod realtime;

#[cfg(target_os = "windows")]
mod wasapi;
#[cfg(target_os = "windows")]
use wasapi as platform;

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod unsupported;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
use unsupported as platform;

mod silent;
mod streams;
use streams::{InputStream, OutputStream, Queue};

mod portable;

#[cfg(test)]
mod measure;

/// Whether streams are kept off the system's devices; see
/// [`silence_audio`]. Tests start so: this crate's own, and those of every
/// crate that turns on `test-fixtures` (core's tests do, as a
/// dev-dependency), since `cfg(test)` doesn't reach a dependency.
static SILENCED: AtomicBool = AtomicBool::new(cfg!(any(test, feature = "test-fixtures")));

/// The variable a test run sets to use the system's devices after all, as
/// the ignored device tests do, with `PULSE_SERVER` naming a private
/// PulseAudio of null sinks so nothing reaches real speakers.
const TEST_AUDIO: &str = "ICEBREAK_TEST_AUDIO";

/// From now on, every stream this process opens is a silent stand-in that
/// takes and gives samples at a device's pace: nothing is heard, the
/// microphone isn't recorded, and other applications aren't listened to,
/// unless [`TEST_AUDIO`] is set. The window's tests call it as they make
/// its state, so no test reaches the speakers it runs beside.
pub fn silence_audio() {
    SILENCED.store(true, Ordering::Relaxed);
}

fn devices() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    !SILENCED.load(Ordering::Relaxed)
        || *ASKED.get_or_init(|| std::env::var_os(TEST_AUDIO).is_some())
}

/// The device's endpoint, as [`lasting`] follows it; none while silent.
#[cfg(feature = "discord")]
fn endpoint(device: Option<&str>, output: bool) -> String {
    if devices() {
        if portable::preferred() {
            portable::endpoint(device, output)
        } else {
            platform::endpoint(device, output)
        }
    } else {
        String::new()
    }
}

#[cfg(feature = "discord")]
mod lasting;
pub mod listing;
#[cfg(feature = "discord")]
pub use lasting::{LastingInput, LastingOutput};

/// Raises the calling thread to the priority audio threads run at, so a
/// busy machine, such as one running a game, doesn't hold up what plays:
/// MMCSS's "Pro Audio" task on Windows, which Discord's and browsers' audio
/// threads take, Android's own priority for audio, and real-time scheduling on
/// Linux, where RealtimeKit lends it a moment later if the user's limits don't
/// allow it. Otherwise the thread carries on as it was. It lasts until the
/// thread ends.
///
/// `thread` names it for the log, which says at info level whether it was
/// raised, and for [`NO_PRIORITY`], which leaves it at normal priority.
#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "only Discord uses it")
)]
pub fn raise_thread_priority(thread: &str) {
    raise(thread, Priority::Playback);
}

/// Raises the calling thread as [`raise_thread_priority`] does, a step below
/// the threads that play, for a microphone's thread and its processing:
/// MMCSS's "Audio" task on Windows. Above every ordinary thread, such as
/// a game's or a stream's encoder, it doesn't hold up what plays.
/// [`NO_PRIORITY`] knows it as `microphone`.
#[cfg(feature = "discord")]
pub fn raise_capture_priority() {
    raise("microphone", Priority::Capture);
}

#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "only Discord uses it")
)]
fn raise(thread: &str, priority: Priority) {
    if priority_off(std::env::var(NO_PRIORITY).ok().as_deref(), thread) {
        tracing::info!(
            thread,
            "an audio thread stays at normal priority, as {NO_PRIORITY} says"
        );
        return;
    }
    let raised = platform::raise_priority(priority);
    #[cfg(target_os = "linux")]
    let raised = match raised {
        // Its own log says what came of it.
        Err(_) if devices() => match realtime::raise_soon(thread, platform::level(priority)) {
            Ok(()) => return,
            Err(error) => Err(error),
        },
        raised => raised,
    };
    match raised {
        Ok(how) => tracing::info!(thread, how, "an audio thread raised its priority"),
        Err(error) => tracing::info!(thread, %error, "an audio thread stays at normal priority"),
    }
}

/// Which audio threads a thread joins in priority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "only Discord uses it")
)]
enum Priority {
    /// Threads that play: a call's and the speakers'.
    Playback,
    /// A microphone's.
    Capture,
}

/// Leaves audio threads at normal priority, to tell whether raising them is
/// what goes wrong on a machine: `1` or `all` for every one, or a list of
/// them, such as `call,speakers,microphone`.
#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "only Discord uses it")
)]
pub const NO_PRIORITY: &str = "ICEBREAK_VOICE_NO_PRIORITY";

/// Whether [`NO_PRIORITY`]'s value leaves `thread` at normal priority.
#[cfg_attr(
    not(feature = "discord"),
    allow(dead_code, reason = "only Discord uses it")
)]
fn priority_off(value: Option<&str>, thread: &str) -> bool {
    match value.map(str::trim) {
        None | Some("" | "0") => false,
        Some("1" | "all") => true,
        Some(list) => list.split(',').any(|name| name.trim() == thread),
    }
}

/// Keeps the whole process running at full speed while held, as a call
/// needs with its window in the background: on Windows the process opts
/// out of power throttling (EcoQoS), which Windows 11 may otherwise give a
/// minimized or hidden window's process, putting its threads on efficient
/// cores at a low clock, and Windows' timer wakes it every millisecond
/// rather than every 15.6, minimized or not. Elsewhere it changes nothing.
/// Holds nest; the last one dropped gives the system its default back.
#[cfg(feature = "discord")]
pub struct FullSpeed(());

#[cfg(feature = "discord")]
static FULL_SPEED: std::sync::Mutex<usize> = std::sync::Mutex::new(0);

#[cfg(feature = "discord")]
impl FullSpeed {
    pub fn hold() -> Self {
        let mut held = FULL_SPEED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *held == 0 {
            platform::full_speed(true);
        }
        *held += 1;
        Self(())
    }
}

#[cfg(feature = "discord")]
impl Drop for FullSpeed {
    fn drop(&mut self) {
        let mut held = FULL_SPEED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *held -= 1;
        if *held == 0 {
            platform::full_speed(false);
        }
    }
}

static SYSTEM_EFFECTS: AtomicBool = AtomicBool::new(false);

/// Lets Windows run its microphone effects, a driver's noise suppression or
/// beamforming, on microphones that open from now on, and on a call's within
/// a couple of seconds. Off, microphones open in raw mode, which skips them,
/// where the device offers it. On Android the phone cancels echo and noise
/// in place of Icebreak ([`phone_cleans`]). Elsewhere it changes nothing.
pub fn set_system_effects(on: bool) {
    SYSTEM_EFFECTS.store(on, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(any(windows, feature = "discord"))]
fn system_effects() -> bool {
    SYSTEM_EFFECTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether the phone cancels the microphone's echo and noise itself, as
/// [`set_system_effects`] asked. Icebreak's own then stay out: one after the
/// other cuts words up.
pub fn phone_cleans() -> bool {
    cfg!(target_os = "android") && SYSTEM_EFFECTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether this system has sound here.
pub const AVAILABLE: bool = cfg!(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "macos",
    target_os = "ios",
    target_os = "android"
));

/// Whether the system has sound of its own here, as cpal falls back on:
/// PulseAudio on Linux and WASAPI on Windows.
const NATIVE: bool = cfg!(any(target_os = "linux", target_os = "windows"));

/// The microphones and speakers cpal finds, named as LiveKit names them; none
/// where it finds none, or while silent.
pub(crate) fn list_devices() -> Option<(
    Vec<icebreak_model::voice::Device>,
    Vec<icebreak_model::voice::Device>,
)> {
    if !devices() {
        return None;
    }
    portable::list()
        .inspect_err(|error| tracing::info!(error = format!("{error:#}"), "cpal lists no devices"))
        .ok()
        .filter(|(microphones, speakers)| !microphones.is_empty() || !speakers.is_empty())
}

#[cfg(all(target_os = "android", feature = "discord"))]
mod others_on_android;
#[cfg(all(target_os = "android", feature = "discord"))]
pub use others_on_android::{screen_sound, set_screen_sound};
#[cfg(target_os = "android")]
pub use portable::initialize_android;

/// The rate every stream runs at, unless it asks for another.
pub const RATE: u32 = 48_000;

/// A sample a stream carries: 16-bit integers or 32-bit floats, in the
/// machine's own byte order.
pub trait Sample: bytemuck::Pod + Default + Send {
    #[doc(hidden)]
    const FLOAT: bool;
}

impl Sample for i16 {
    const FLOAT: bool = false;
}

impl Sample for f32 {
    const FLOAT: bool = true;
}

/// What a stream carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Format {
    pub rate: u32,
    pub channels: u16,
    pub float: bool,
}

impl Format {
    fn of<S: Sample>(rate: u32, channels: u16) -> Self {
        Self {
            rate,
            channels,
            float: S::FLOAT,
        }
    }

    pub fn frame_bytes(self) -> usize {
        usize::from(self.channels) * if self.float { 4 } else { 2 }
    }

    /// The bytes `duration` of this takes.
    pub fn bytes(self, duration: Duration) -> usize {
        (u128::from(self.rate) * duration.as_micros() / 1_000_000) as usize * self.frame_bytes()
    }
}

/// Samples as the bytes they're made of.
fn bytes<S: Sample>(samples: &[S]) -> &[u8] {
    bytemuck::cast_slice(samples)
}

fn bytes_mut<S: Sample>(samples: &mut [S]) -> &mut [u8] {
    bytemuck::cast_slice_mut(samples)
}

/// Speakers Icebreak plays to, until dropped.
pub struct Output<S: Sample> {
    stream: OutputStream,
    _samples: PhantomData<S>,
}

impl<S: Sample> Output<S> {
    /// Opens `speaker` for `channels` at `rate`. The system lists the stream
    /// as `name`. Writing waits once about `queue` is waiting to play, or
    /// what the system chooses for none.
    pub fn open(
        speaker: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        queue: Option<Duration>,
    ) -> Result<Self> {
        Self::open_as(speaker, name, rate, channels, Queue::Fixed(queue))
    }

    /// As [`Output::open`] keeping `queue`, which [`Output::resize`] changes
    /// while it plays, up to `most`.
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
        let queue = Queue::Adjustable { first: queue, most };
        Self::open_as(speaker, name, rate, channels, queue)
    }

    fn open_as(
        speaker: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        queue: Queue,
    ) -> Result<Self> {
        let format = Format::of::<S>(rate, channels);
        let stream = OutputStream::open(speaker, name, format, queue)?;
        Ok(Self {
            stream,
            _samples: PhantomData,
        })
    }

    /// Changes what speakers opened as adjustable keep queued, dropping
    /// nothing.
    #[cfg_attr(
        not(feature = "discord"),
        allow(dead_code, reason = "only Discord uses it")
    )]
    pub fn resize(&mut self, queue: Duration) -> Result<()> {
        self.stream.resize(queue)
    }

    /// As [`Output::open`], but speakers that are gone or won't open give way
    /// to the default ones.
    pub fn open_or_default(
        speaker: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        queue: Option<Duration>,
    ) -> Result<Self> {
        match Self::open(speaker, name, rate, channels, queue) {
            Err(error) if speaker.is_some() => {
                tracing::warn!(
                    error = format!("{error:#}"),
                    stream = name,
                    "playing on the default speakers"
                );
                Self::open(None, name, rate, channels, queue)
            }
            opened => opened,
        }
    }

    /// Queues interleaved samples to play, waiting while the queue is full.
    pub fn write(&mut self, samples: &[S]) -> Result<()> {
        self.stream.write(bytes(samples))
    }

    /// Waits until everything queued has played.
    pub fn drain(&mut self) -> Result<()> {
        self.stream.drain()
    }

    /// Drops everything queued and not yet played.
    #[cfg_attr(
        not(feature = "discord"),
        allow(dead_code, reason = "only Discord uses it")
    )]
    pub fn flush(&mut self) {
        self.stream.flush();
    }

    /// How long until what's written now is heard.
    #[cfg_attr(
        not(feature = "discord"),
        allow(dead_code, reason = "only Discord uses it")
    )]
    pub fn latency(&self) -> Duration {
        self.stream.latency()
    }
}

/// A microphone Icebreak records, until dropped.
pub struct Input<S: Sample> {
    stream: InputStream,
    _samples: PhantomData<S>,
}

impl<S: Sample> Input<S> {
    /// Opens `microphone` for `channels` at `rate`, delivering about
    /// `fragment` at a time. The system lists the stream as `name`.
    pub fn open(
        microphone: Option<&str>,
        name: &'static str,
        rate: u32,
        channels: u16,
        fragment: Duration,
    ) -> Result<Self> {
        let format = Format::of::<S>(rate, channels);
        let stream = InputStream::open(microphone, name, format, fragment)?;
        Ok(Self {
            stream,
            _samples: PhantomData,
        })
    }

    /// Fills `samples` with what the microphone hears next, interleaved,
    /// waiting for it.
    pub fn read(&mut self, samples: &mut [S]) -> Result<()> {
        self.stream.read(bytes_mut(samples))
    }
}

/// What [`others`] hears from the other applications playing.
#[cfg(feature = "discord")]
pub enum Heard<'a> {
    /// An application started playing, and the process playing it when the
    /// system says which.
    Started {
        source: u32,
        process: Option<u32>,
    },
    /// Interleaved stereo at [`RATE`] from one.
    Samples {
        source: u32,
        samples: &'a [f32],
    },
    Stopped {
        source: u32,
    },
}

/// Playback applications the system can isolate independently of a window.
#[cfg(feature = "discord")]
pub fn playback_apps(skip: fn(&str) -> bool) -> Vec<icebreak_model::voice::PlaybackApp> {
    #[cfg(target_os = "linux")]
    if devices() {
        return platform::playback_apps(skip).unwrap_or_else(|error| {
            tracing::warn!(%error, "could not list playing applications");
            Vec::new()
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = skip;
    Vec::new()
}

/// Hears the selected application or all other applications, at [`RATE`] in
/// stereo, on a thread of its own until `stop`. Linux can select one
/// application and excludes both Icebreak and the clients named by `skip`.
/// Windows mixes all applications except Icebreak into one stream.
/// Returns once it hears, or with why it can't.
#[cfg(feature = "discord")]
pub fn others(
    only: Option<Arc<icebreak_model::voice::PlaybackApp>>,
    skip: fn(&str) -> bool,
    heard: impl FnMut(Heard<'_>) + Send + 'static,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<()>> {
    if !devices() {
        anyhow::bail!("Icebreak hears no other applications in tests");
    }
    #[cfg(target_os = "linux")]
    {
        platform::others(only, skip, Box::new(heard), stop)
    }
    #[cfg(not(target_os = "linux"))]
    {
        anyhow::ensure!(only.is_none(), "Playback application unavailable");
        #[cfg(target_os = "android")]
        return {
            let _ = skip;
            others_on_android::others(Box::new(heard), stop)
        };
        #[cfg(not(target_os = "android"))]
        platform::others(skip, Box::new(heard), stop)
    }
}

/// Captures only the application owning a window and its child processes.
/// Unsupported platforms fail without falling back to a broader audio source.
#[cfg(feature = "discord")]
pub fn window_audio(
    window: u64,
    heard: impl FnMut(Heard<'_>) + Send + 'static,
    stop: Arc<AtomicBool>,
) -> Result<JoinHandle<()>> {
    #[cfg(windows)]
    {
        platform::window_audio(window, Box::new(heard), stop)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, heard, stop);
        anyhow::bail!("Application audio capture is only supported on Windows")
    }
}

/// The program each of `windows` belongs to, by its file's name in lower
/// case (`game.exe`), where the system names it: what an application chosen
/// for a stream's sound is remembered by, as its windows' ids end with it.
/// Only Windows names it.
pub fn window_programs(windows: &[u64]) -> Vec<Option<String>> {
    #[cfg(all(windows, feature = "discord"))]
    {
        platform::window_programs(windows)
    }
    #[cfg(not(all(windows, feature = "discord")))]
    {
        vec![None; windows.len()]
    }
}

#[cfg(feature = "discord")]
type Hear = Box<dyn FnMut(Heard<'_>) + Send>;

#[cfg(test)]
mod tests;
