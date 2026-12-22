//! Sound through cpal: ALSA's, WASAPI's, CoreAudio's and AAudio's devices
//! behind one API, with PulseAudio's, or PipeWire's PulseAudio server's, on
//! Linux. It's the only sound macOS, iOS and Android have, and what Linux
//! plays and records with before falling back on [`super::pulse`]; Windows
//! keeps WASAPI first, for its raw-mode microphone ([`super::wasapi`]).
//! `ICEBREAK_AUDIO` is `cpal` or `native` to choose.
//!
//! cpal calls back from the device's thread. A [`Queue`] of fixed size sits
//! between it and the caller's blocking [`Output::write`] and
//! [`Input::read`], with the memory and the waiting the other backends have.
//!
//! A device is named by its id from [`icebreak_model::voice::State`]: LiveKit's, which
//! is the endpoint's own id where the system gives one, and `name:` and the
//! device's description where it gives none, as with PulseAudio's. cpal's
//! PulseAudio host describes a sink or source by the server's description
//! too, so one name finds the same device in both.

mod queue;

use std::{
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow};
use cpal::{
    BufferSize, Device, ErrorKind, SampleFormat, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use self::queue::Queue;
use super::Format;
use icebreak_model::voice::NAMED;

/// What a device takes or gives at a time, where it lets Icebreak choose.
const PERIOD: Duration = Duration::from_millis(10);
/// How much waits to play when the caller asks for the system's choice.
const SOUND_QUEUE: Duration = Duration::from_millis(100);
/// How much of a microphone's sound waits for the caller to read it.
const HEARD: Duration = Duration::from_millis(400);
/// How long a device has to open a stream.
const OPENING: Duration = Duration::from_secs(5);

/// Whether streams open here first: where the system has no sound of its own
/// (macOS, iOS, Android), or the variable says so. On Linux libpulse stays
/// first: cpal's PulseAudio host costs about 0.9 MB more and leaves the
/// streams unnamed in the system's mixer.
pub fn preferred() -> bool {
    static PREFERRED: OnceLock<bool> = OnceLock::new();
    *PREFERRED.get_or_init(|| match std::env::var("ICEBREAK_AUDIO").as_deref() {
        Ok("cpal") => true,
        Ok("native") => !super::NATIVE,
        _ => !super::NATIVE,
    })
}

/// Whether `ICEBREAK_AUDIO=cpal` says to use no other backend, as a test of
/// cpal's own does.
pub fn only() -> bool {
    std::env::var("ICEBREAK_AUDIO").as_deref() == Ok("cpal")
}

/// The host devices are found on, kept for good: a PulseAudio host that is
/// made and dropped for each sound leaves about 190 kB of its connection
/// behind each time, and one kept costs about 0.9 MB once.
static HOST: Mutex<Option<Arc<cpal::Host>>> = Mutex::new(None);

fn new_host() -> Arc<cpal::Host> {
    #[cfg(target_os = "linux")]
    if let Ok(host) = cpal::host_from_id(cpal::HostId::PulseAudio) {
        return Arc::new(host);
    }
    Arc::new(cpal::default_host())
}

/// The shared host, made if there is none, and whether there was one.
fn host() -> (Arc<cpal::Host>, bool) {
    let mut held = HOST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let shared = held.is_some();
    (held.get_or_insert_with(new_host).clone(), shared)
}

/// The sound server didn't answer a host that had: it has restarted.
#[derive(Debug)]
struct Unreachable(String);

impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unreachable {}

/// The device `id` names, or the default, and the host it's on. The host is
/// made anew once if it can't list devices, as when the sound server has
/// restarted; one made for each missing device would leave a connection
/// behind each time.
fn device(id: Option<&str>, output: bool) -> Result<(Device, Arc<cpal::Host>)> {
    let (mut host, shared) = host();
    let found = match find(&host, id, output) {
        Err(error) if shared && error.is::<Unreachable>() => {
            host = new_host();
            *HOST.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(host.clone());
            find(&host, id, output)
        }
        found => found,
    };
    found.map(|device| (device, host))
}

fn find(host: &cpal::Host, id: Option<&str>, output: bool) -> Result<Device> {
    let gone = if output {
        "these speakers are no longer connected"
    } else {
        "this microphone is no longer connected"
    };
    let default = || {
        if output {
            host.default_output_device()
        } else {
            host.default_input_device()
        }
    };
    let name = match id.map(|id| id.strip_prefix(NAMED).ok_or(id)) {
        None => return default().context(gone),
        Some(Ok(name)) if name.starts_with("default: ") => return default().context(gone),
        wanted => wanted,
    };
    host.devices()
        .map_err(|error| Unreachable(error.to_string()))?
        .filter(|device| {
            if output {
                device.supports_output()
            } else {
                device.supports_input()
            }
        })
        .find(|device| match name {
            Some(Ok(name)) => device
                .description()
                .is_ok_and(|description| description.name() == name),
            Some(Err(id)) => device
                .id()
                .is_ok_and(|found| found.id() == id || found.to_string() == id),
            None => false,
        })
        .context(gone)
}

/// The device a stream for `id` would open on now, which changes when the
/// default does: cpal's streams stay on the device they opened on. Empty
/// when there is none.
#[cfg(any(feature = "discord", test))]
pub fn endpoint(id: Option<&str>, output: bool) -> String {
    device(id, output)
        .ok()
        .and_then(|(device, _)| device.id().ok())
        .map(|id| id.id().to_owned())
        .unwrap_or_default()
}

/// The microphones and then the speakers the system has, named as LiveKit
/// names them, for when LiveKit's own list is out of reach.
pub fn list() -> Result<(
    Vec<icebreak_model::voice::Device>,
    Vec<icebreak_model::voice::Device>,
)> {
    let (host, _) = host();
    let (mut microphones, mut speakers) = (Vec::new(), Vec::new());
    for device in host.devices().map_err(|error| anyhow!("{error}"))? {
        let (Ok(id), Ok(description)) = (device.id(), device.description()) else {
            continue;
        };
        // PulseAudio's monitors are what other applications play, not
        // microphones.
        if id.id().ends_with(".monitor") {
            continue;
        }
        let listed = icebreak_model::voice::Device {
            id: if cfg!(windows) {
                id.id().to_owned()
            } else {
                format!("{NAMED}{}", description.name())
            },
            name: description.name().to_owned(),
        };
        if device.supports_input() {
            microphones.push(listed.clone());
        }
        if device.supports_output() {
            speakers.push(listed);
        }
    }
    // As libwebrtc lists PulseAudio's: the default first, by its name.
    if cfg!(target_os = "linux") {
        let first = |default: Option<Device>, listed: &mut Vec<icebreak_model::voice::Device>| {
            let name = default?.description().ok()?.name().to_owned();
            let name = format!("default: {name}");
            listed.insert(
                0,
                icebreak_model::voice::Device {
                    id: format!("{NAMED}{name}"),
                    name,
                },
            );
            Some(())
        };
        first(host.default_input_device(), &mut microphones);
        first(host.default_output_device(), &mut speakers);
    }
    Ok((microphones, speakers))
}

/// Opens a stream on `device`: with `period` frames a callback if the device
/// takes that choice, and with its own choice if not.
fn open_stream(
    format: Format,
    period: Duration,
    build: impl Fn(StreamConfig, SampleFormat) -> Result<Stream, cpal::Error>,
) -> Result<Stream> {
    let sample_format = if format.float {
        SampleFormat::F32
    } else {
        SampleFormat::I16
    };
    let config = |buffer_size| StreamConfig {
        channels: format.channels,
        sample_rate: format.rate,
        buffer_size,
    };
    let frames = format.bytes(period) / format.frame_bytes();
    let stream = build(config(BufferSize::Fixed(frames as u32)), sample_format)
        .or_else(|_| build(config(BufferSize::Default), sample_format))
        .map_err(|error| anyhow!("{error}"))?;
    stream.play().map_err(|error| anyhow!("{error}"))?;
    Ok(stream)
}

/// What the device says when its stream goes wrong, to the callers waiting.
fn failing(queue: &Arc<Queue>) -> impl FnMut(cpal::Error) + Send + use<> {
    let queue = queue.clone();
    move |error| match error.kind() {
        // The stream carries on: after a gap, or on another device.
        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied => {
            tracing::debug!(%error, "an audio stream hiccuped");
        }
        _ => queue.fail(error.to_string()),
    }
}

/// How much waits for a device that holds two periods itself, so the whole is
/// `queue`.
fn waiting(queue: Duration) -> Duration {
    queue.saturating_sub(PERIOD * 2).max(PERIOD * 2)
}

pub struct Output {
    queue: Arc<Queue>,
    _stream: Stream,
    _host: Arc<cpal::Host>,
}

impl Output {
    pub fn open(
        speaker: Option<&str>,
        _name: &'static str,
        format: Format,
        queue: Option<Duration>,
    ) -> Result<Self> {
        let (device, host) = device(speaker, true)?;
        let queue = Arc::new(Queue::new(format, queue.map_or(SOUND_QUEUE, waiting)));
        let stream = open_stream(format, PERIOD, |config, sample_format| {
            let failed = failing(&queue);
            let queue = queue.clone();
            device.build_output_stream_raw(
                config,
                sample_format,
                move |data, info| {
                    let when = info.timestamp();
                    queue.take(
                        data.bytes_mut(),
                        when.playback.saturating_duration_since(when.callback),
                    );
                },
                failed,
                Some(OPENING),
            )
        })?;
        Ok(Self {
            queue,
            _stream: stream,
            _host: host,
        })
    }

    /// As [`Self::open`] keeping `queue`, which [`Self::resize`] changes up
    /// to `most`.
    pub fn open_adjustable(
        speaker: Option<&str>,
        name: &'static str,
        format: Format,
        queue: Duration,
        most: Duration,
    ) -> Result<Self> {
        let output = Self::open(speaker, name, format, Some(most))?;
        output.resize(queue)?;
        Ok(output)
    }

    /// Keeps `queue` queued from here on.
    pub fn resize(&self, queue: Duration) -> Result<()> {
        self.queue.keep(waiting(queue));
        Ok(())
    }

    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        self.queue.write(bytes)
    }

    pub fn drain(&self) -> Result<()> {
        self.queue.drain()
    }

    pub fn flush(&self) {
        self.queue.flush();
    }

    pub fn latency(&self) -> Duration {
        self.queue.latency()
    }
}

pub struct Input {
    queue: Arc<Queue>,
    _stream: Stream,
    _host: Arc<cpal::Host>,
}

impl Input {
    pub fn open(
        microphone: Option<&str>,
        _name: &'static str,
        format: Format,
        fragment: Duration,
    ) -> Result<Self> {
        let (device, host) = device(microphone, false)?;
        let queue = Arc::new(Queue::new(format, HEARD.max(fragment * 4)));
        let stream = open_stream(format, fragment, |config, sample_format| {
            let failed = failing(&queue);
            let queue = queue.clone();
            device.build_input_stream_raw(
                config,
                sample_format,
                move |data, _| queue.give(data.bytes()),
                failed,
                Some(OPENING),
            )
        })?;
        Ok(Self {
            queue,
            _stream: stream,
            _host: host,
        })
    }

    pub fn read(&self, bytes: &mut [u8]) -> Result<()> {
        self.queue.read(bytes)
    }
}

/// Gives cpal the Java VM and the context it opens AAudio through, which
/// Rune's own JNI layer doesn't, and, with LiveKit's calls built in, gives
/// LiveKit's libwebrtc the same, for its Java classes: call it once from the
/// app's entry point before any sound or call. `vm` is the `JavaVM`, and
/// `context` a global reference to the application's `Context`.
///
/// # Safety
/// Both must be valid for as long as the process runs.
#[cfg(target_os = "android")]
pub unsafe fn initialize_android(vm: *mut std::ffi::c_void, context: *mut std::ffi::c_void) {
    // SAFETY: as the caller promises.
    unsafe { ndk_context::initialize_android_context(vm, context) };
    // SAFETY: as the caller promises.
    #[cfg(feature = "livekit")]
    unsafe {
        initialize_livekit(vm, context)
    };
}

/// [`initialize_android`]'s part for LiveKit's libwebrtc.
///
/// # Safety
/// As for [`initialize_android`].
#[cfg(all(target_os = "android", feature = "livekit"))]
unsafe fn initialize_livekit(vm: *mut std::ffi::c_void, context: *mut std::ffi::c_void) {
    // SAFETY: as the caller promises; the context lives as long as the
    // process, so the borrowed `JObject` never outlives it.
    unsafe {
        let Ok(vm) = jni::JavaVM::from_raw(vm.cast()) else {
            return;
        };
        let context = jni::objects::JObject::from_raw(context.cast());
        if !livekit::webrtc::android::initialize_android_context(&vm, &context) {
            tracing::warn!("libwebrtc could not find its Java classes; calls will fail");
        }
    }
}
