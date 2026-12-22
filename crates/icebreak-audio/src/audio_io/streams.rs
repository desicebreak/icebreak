//! The backend a stream opens on: cpal's ([`super::portable`]) where it's
//! preferred, the system's own ([`super::platform`]) where it isn't or
//! cpal can't open the device, and a silent stand-in while
//! [`super::silence_audio`] holds.

use std::time::Duration;

use anyhow::Result;

use super::{Format, NATIVE, devices, platform, portable, silent};

/// How much a stream keeps queued to play.
#[derive(Clone, Copy)]
pub enum Queue {
    /// Set as it opens, to what's asked or else what the system chooses.
    Fixed(Option<Duration>),
    /// What [`OutputStream::resize`] changes while it plays, from `first` up
    /// to `most`.
    Adjustable { first: Duration, most: Duration },
}

pub enum OutputStream {
    Portable(portable::Output),
    Native(platform::Output),
    Silent(silent::Output),
}

impl OutputStream {
    pub fn open(
        speaker: Option<&str>,
        name: &'static str,
        format: Format,
        queue: Queue,
    ) -> Result<Self> {
        if !devices() {
            let queue = match queue {
                Queue::Fixed(queue) => queue,
                Queue::Adjustable { first, .. } => Some(first),
            };
            return Ok(Self::Silent(silent::Output::open(format, queue)));
        }
        if portable::preferred() {
            let opened = match queue {
                Queue::Fixed(queue) => portable::Output::open(speaker, name, format, queue),
                Queue::Adjustable { first, most } => {
                    portable::Output::open_adjustable(speaker, name, format, first, most)
                }
            };
            match opened {
                Ok(output) => return Ok(Self::Portable(output)),
                Err(error) if NATIVE && !portable::only() => tracing::info!(
                    error = format!("{error:#}"),
                    stream = name,
                    "cpal opened no speakers; trying the system's own sound"
                ),
                Err(error) => return Err(error),
            }
        }
        match queue {
            Queue::Fixed(queue) => platform::Output::open(speaker, name, format, queue),
            Queue::Adjustable { first, most } => {
                platform::Output::open_adjustable(speaker, name, format, first, most)
            }
        }
        .map(Self::Native)
    }

    /// Changes what an adjustable stream keeps queued, dropping nothing; a
    /// fixed one stays as it is.
    pub fn resize(&mut self, queue: Duration) -> Result<()> {
        match self {
            Self::Portable(stream) => stream.resize(queue),
            Self::Native(stream) => stream.resize(queue),
            Self::Silent(stream) => {
                stream.resize(queue);
                Ok(())
            }
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        match self {
            Self::Portable(stream) => stream.write(bytes),
            Self::Native(stream) => stream.write(bytes),
            Self::Silent(stream) => {
                stream.write(bytes);
                Ok(())
            }
        }
    }

    pub fn drain(&mut self) -> Result<()> {
        match self {
            Self::Portable(stream) => stream.drain(),
            Self::Native(stream) => stream.drain(),
            Self::Silent(stream) => {
                stream.drain();
                Ok(())
            }
        }
    }

    pub fn flush(&mut self) {
        match self {
            Self::Portable(stream) => stream.flush(),
            Self::Native(stream) => stream.flush(),
            Self::Silent(stream) => stream.flush(),
        }
    }

    pub fn latency(&self) -> Duration {
        match self {
            Self::Portable(stream) => stream.latency(),
            Self::Native(stream) => stream.latency(),
            Self::Silent(stream) => stream.latency(),
        }
    }
}

pub enum InputStream {
    Portable(portable::Input),
    Native(platform::Input),
    Silent(silent::Input),
}

impl InputStream {
    pub fn open(
        microphone: Option<&str>,
        name: &'static str,
        format: Format,
        fragment: Duration,
    ) -> Result<Self> {
        if !devices() {
            return Ok(Self::Silent(silent::Input::open(format)));
        }
        if portable::preferred() {
            match portable::Input::open(microphone, name, format, fragment) {
                Ok(input) => return Ok(Self::Portable(input)),
                Err(error) if NATIVE && !portable::only() => tracing::info!(
                    error = format!("{error:#}"),
                    stream = name,
                    "cpal opened no microphone; trying the system's own sound"
                ),
                Err(error) => return Err(error),
            }
        }
        platform::Input::open(microphone, name, format, fragment).map(Self::Native)
    }

    pub fn read(&mut self, bytes: &mut [u8]) -> Result<()> {
        match self {
            Self::Portable(stream) => stream.read(bytes),
            Self::Native(stream) => stream.read(bytes),
            Self::Silent(stream) => {
                stream.read(bytes);
                Ok(())
            }
        }
    }
}
