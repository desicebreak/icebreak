//! Systems Icebreak has no sound backend for yet.

use std::time::Duration;

use anyhow::{Result, bail};

use super::Format;

const UNSUPPORTED: &str = "Icebreak has no sound on this system yet.";

#[cfg(not(target_os = "android"))]
#[cfg_attr(not(feature = "discord"), allow(dead_code))]
pub fn raise_priority(_: super::Priority) -> Result<&'static str, String> {
    Err(UNSUPPORTED.to_owned())
}

/// Android runs an app's threads at a nice value it may lower itself, as
/// `Process.setThreadPriority` does: `THREAD_PRIORITY_URGENT_AUDIO` for what
/// plays and `THREAD_PRIORITY_AUDIO` for a microphone, whose thread
/// suppresses its noise and loses sound when others hold it up.
#[cfg(target_os = "android")]
#[cfg_attr(not(feature = "discord"), allow(dead_code))]
pub fn raise_priority(priority: super::Priority) -> Result<&'static str, String> {
    let (nice, how) = match priority {
        super::Priority::Playback => (-19, "THREAD_PRIORITY_URGENT_AUDIO"),
        super::Priority::Capture => (-16, "THREAD_PRIORITY_AUDIO"),
    };
    // SAFETY: 0 is the calling thread, as Linux takes `PRIO_PROCESS`.
    if unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, nice) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(how)
}

#[cfg(feature = "discord")]
pub fn full_speed(_: bool) {}

pub struct Output;

impl Output {
    pub fn open(_: Option<&str>, _: &'static str, _: Format, _: Option<Duration>) -> Result<Self> {
        bail!(UNSUPPORTED)
    }

    pub fn open_adjustable(
        _: Option<&str>,
        _: &'static str,
        _: Format,
        _: Duration,
        _: Duration,
    ) -> Result<Self> {
        bail!(UNSUPPORTED)
    }

    pub fn resize(&mut self, _: Duration) -> Result<()> {
        bail!(UNSUPPORTED)
    }

    pub fn write(&mut self, _: &[u8]) -> Result<()> {
        bail!(UNSUPPORTED)
    }

    pub fn drain(&mut self) -> Result<()> {
        bail!(UNSUPPORTED)
    }

    pub fn flush(&mut self) {}

    pub fn latency(&self) -> Duration {
        Duration::ZERO
    }
}

pub struct Input;

impl Input {
    pub fn open(_: Option<&str>, _: &'static str, _: Format, _: Duration) -> Result<Self> {
        bail!(UNSUPPORTED)
    }

    pub fn read(&mut self, _: &mut [u8]) -> Result<()> {
        bail!(UNSUPPORTED)
    }
}

#[cfg(feature = "discord")]
pub fn endpoint(_: Option<&str>, _: bool) -> String {
    String::new()
}

#[cfg(all(feature = "discord", not(target_os = "android")))]
pub fn others(
    _: fn(&str) -> bool,
    _: super::Hear,
    _: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<std::thread::JoinHandle<()>> {
    bail!("Icebreak shares no sound on this system yet")
}
