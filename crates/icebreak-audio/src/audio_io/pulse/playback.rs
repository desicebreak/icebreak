//! Speakers whose queue changes while they play. `pa_simple` fixes a
//! stream's queue when it opens, and opening another to change it leaves a
//! gap, so this holds the stream itself and asks the server for another
//! size.

use std::time::Duration;

use anyhow::{Context as _, Result, anyhow, bail};
use libpulse_binding::{
    context::Context,
    mainloop::standard::{IterateResult, Mainloop},
    operation,
    stream::{FlagSet, Latency, SeekMode, State, Stream},
};

use super::{Format, attributes, connect, iterate, spec};

/// The most events handled without waiting at one go.
const PENDING: u32 = 64;

/// One stream on a connection of its own. Nothing runs between calls: each
/// handles what the server sent since the last.
pub struct Playback {
    // Dropped in this order: the stream, its connection, their loop.
    stream: Stream,
    context: Context,
    mainloop: Mainloop,
    format: Format,
}

// SAFETY: the loop, the connection and the stream refer only to each other,
// and all three move together.
unsafe impl Send for Playback {}

impl Playback {
    pub fn open(sink: Option<&str>, name: &str, format: Format, queue: Duration) -> Result<Self> {
        let (mainloop, mut context) = connect()?;
        let spec = spec(format)?;
        let stream =
            Stream::new(&mut context, name, &spec, None).context("no PulseAudio stream")?;
        let mut playback = Self {
            stream,
            context,
            mainloop,
            format,
        };
        // As `pa_simple` connects its streams.
        let flags =
            FlagSet::ADJUST_LATENCY | FlagSet::INTERPOLATE_TIMING | FlagSet::AUTO_TIMING_UPDATE;
        playback
            .stream
            .connect_playback(sink, Some(&attributes(format, queue)?), flags, None, None)
            .map_err(|error| anyhow!("{error}"))?;
        loop {
            iterate(&mut playback.mainloop)?;
            match playback.stream.get_state() {
                State::Ready => return Ok(playback),
                State::Failed | State::Terminated => bail!("the sound server refused the stream"),
                _ => {}
            }
        }
    }

    /// Queues `bytes`, waiting while the queue is full.
    pub fn write(&mut self, mut bytes: &[u8]) -> Result<()> {
        let frame = self.format.frame_bytes();
        while bytes.len() >= frame {
            self.pending()?;
            self.alive()?;
            let room = self.stream.writable_size().unwrap_or(0);
            let length = room.min(bytes.len()) / frame * frame;
            if length == 0 {
                iterate(&mut self.mainloop)?;
                continue;
            }
            let (now, later) = bytes.split_at(length);
            self.stream
                .write(now, None, 0, SeekMode::Relative)
                .map_err(|error| anyhow!("{error}"))?;
            bytes = later;
        }
        // `AUTO_TIMING_UPDATE` and `INTERPOLATE_TIMING` keep cached timing info
        // fresh; drain queued events and only query synchronously if missing.
        self.pending()?;
        if self.stream.get_latency().is_err() {
            self.time()?;
        }
        Ok(())
    }

    /// Asks the server where the stream is, for [`Self::latency`]: the loop
    /// runs only during calls, so what came by itself may be old, and reads
    /// as nothing queued once it is. This sends what's written, too.
    fn time(&mut self) -> Result<()> {
        let timed = self.stream.update_timing_info(None);
        while timed.get_state() == operation::State::Running {
            self.alive()?;
            iterate(&mut self.mainloop)?;
        }
        Ok(())
    }

    /// Keeps `queue` queued from here on. A longer queue fills with what's
    /// written next, and a shorter one plays down to it: nothing queued is
    /// dropped.
    pub fn resize(&mut self, queue: Duration) -> Result<()> {
        let attributes = attributes(self.format, queue)?;
        drop(self.stream.set_buffer_attr(&attributes, |_| {}));
        self.pending()
    }

    pub fn drain(&mut self) -> Result<()> {
        let drained = self.stream.drain(None);
        while drained.get_state() == operation::State::Running {
            self.alive()?;
            iterate(&mut self.mainloop)?;
        }
        Ok(())
    }

    pub fn flush(&mut self) {
        drop(self.stream.flush(None));
        let _ = self.pending();
    }

    /// How long until what's written now is heard; zero until the server has
    /// said.
    pub fn latency(&self) -> Duration {
        match self.stream.get_latency() {
            Ok(Latency::Positive(latency)) => Duration::from_micros(latency.0),
            _ => Duration::ZERO,
        }
    }

    fn alive(&self) -> Result<()> {
        if self.stream.get_state() != State::Ready {
            bail!("the sound server stopped the stream");
        }
        Ok(())
    }

    /// Handles what's waiting to be read or sent, without waiting for more.
    fn pending(&mut self) -> Result<()> {
        for _ in 0..PENDING {
            match self.mainloop.iterate(false) {
                IterateResult::Success(0) => break,
                IterateResult::Success(_) => {}
                IterateResult::Quit(_) | IterateResult::Err(_) => {
                    bail!("the sound server connection ended")
                }
            }
        }
        Ok(())
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        let _ = self.stream.disconnect();
        self.context.disconnect();
    }
}
