//! Opus at 48 kHz for every call, Discord's and Matrix's, through ropus: a
//! Rust port of libopus that encodes and decodes bit-exactly as libopus's
//! fixed-point build does, with libopus's own controls, so it stands in for
//! it control for control. The A/B test beside it ([`libopus_ab`]) compares
//! it with the libopus in libwebrtc's archive, which Discord voice used
//! before.

use anyhow::{Result, bail};
use ropus::{OpusDecoder, OpusEncoder};

const RATE: i32 = 48_000;
const APPLICATION_VOIP: i32 = 2048;
const APPLICATION_AUDIO: i32 = 2049;

/// What an encoder is tuned for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Application {
    /// Speech, as a microphone sends.
    Voice,
    /// Anything else, such as a shared screen's sound.
    Audio,
}

/// An Opus encoder at 48 kHz. The codec's state is boxed, as libopus kept
/// it on the heap, so moving an encoder copies a pointer.
pub struct Encoder {
    raw: Box<OpusEncoder>,
    channels: usize,
}

/// Checks what an encoder control answered: `OPUS_OK` or a negative code,
/// so a refused setting isn't left looking as if it took.
fn check(outcome: i32, setting: &str) -> Result<()> {
    if outcome < 0 {
        bail!("Opus couldn't set {setting} ({outcome})");
    }
    Ok(())
}

impl Encoder {
    pub fn new(channels: u16, application: Application, bitrate: i32) -> Result<Self> {
        let voip = application == Application::Voice;
        let code = if voip {
            APPLICATION_VOIP
        } else {
            APPLICATION_AUDIO
        };
        let raw = match OpusEncoder::new(RATE, i32::from(channels), code) {
            Ok(raw) => Box::new(raw),
            Err(error) => bail!("could not start the Opus encoder ({error})"),
        };
        let mut encoder = Self {
            raw,
            channels: usize::from(channels),
        };
        // A control the codec refuses leaves the encoder at defaults that
        // don't match what the caller asked for, so report it.
        encoder.set_bitrate(bitrate)?;
        if voip {
            // Forward error correction lets a receiver rebuild a lost packet
            // from the next one; it costs bits only when loss is expected.
            check(encoder.raw.set_inband_fec(1), "inband FEC")?;
            check(encoder.raw.set_packet_loss_perc(5), "the packet loss")?;
        }
        Ok(encoder)
    }

    /// Changes the bit rate, in bit/s, from the next frame on.
    pub fn set_bitrate(&mut self, bitrate: i32) -> Result<()> {
        check(self.raw.set_bitrate(bitrate), "the bitrate")
    }

    /// Spends the bit rate on every frame (`true`), or on average, as
    /// Opus does unless told.
    pub fn set_constant_bitrate(&mut self, constant: bool) -> Result<()> {
        check(self.raw.set_vbr(i32::from(!constant)), "constant bitrate")
    }

    /// Encodes one frame of interleaved samples into `out`, returning the
    /// packet's length.
    pub fn encode_float(&mut self, pcm: &[f32], out: &mut [u8]) -> Result<usize> {
        let frame = (pcm.len() / self.channels) as i32;
        let room = out.len().min(i32::MAX as usize) as i32;
        encoded(self.raw.encode_float(pcm, frame, out, room))
    }

    /// Encodes one frame of interleaved 16-bit samples into `out`, as
    /// [`Self::encode_float`] does.
    pub fn encode(&mut self, pcm: &[i16], out: &mut [u8]) -> Result<usize> {
        let frame = (pcm.len() / self.channels) as i32;
        let room = out.len().min(i32::MAX as usize) as i32;
        encoded(self.raw.encode(pcm, frame, out, room))
    }
}

fn encoded(outcome: Result<i32, i32>) -> Result<usize> {
    match outcome {
        Ok(length) if length >= 0 => Ok(length as usize),
        Ok(error) | Err(error) => bail!("Opus couldn't encode a frame ({error})"),
    }
}

/// An Opus decoder at 48 kHz, boxed as [`Encoder`] is.
pub struct Decoder {
    raw: Box<OpusDecoder>,
    channels: usize,
}

impl Decoder {
    pub fn new(channels: u16) -> Result<Self> {
        match OpusDecoder::new(RATE, i32::from(channels)) {
            Ok(raw) => Ok(Self {
                raw: Box::new(raw),
                channels: usize::from(channels),
            }),
            Err(error) => bail!("could not start the Opus decoder ({error})"),
        }
    }

    /// Decodes a packet into interleaved samples, returning the samples per
    /// channel. `fec` reads the forward error correction a packet carries
    /// for the one before it.
    pub fn decode(&mut self, packet: &[u8], pcm: &mut [i16], fec: bool) -> Result<usize> {
        self.run(Some(packet), pcm, fec)
    }

    /// Conceals a lost packet, filling all of `pcm`: a frame's worth of
    /// sound that carries on from the last.
    pub fn conceal(&mut self, pcm: &mut [i16]) -> Result<usize> {
        self.run(None, pcm, false)
    }

    fn run(&mut self, packet: Option<&[u8]>, pcm: &mut [i16], fec: bool) -> Result<usize> {
        let frame = (pcm.len() / self.channels) as i32;
        match self.raw.decode(packet, pcm, frame, fec) {
            Ok(samples) if samples >= 0 => Ok(samples as usize),
            Ok(error) | Err(error) => bail!("Opus couldn't decode a packet ({error})"),
        }
    }
}

pub mod playout;
mod surplus;

pub use playout::{Playout, SPLICE, splice};
pub use surplus::Surplus;

#[cfg(test)]
mod libopus_ab;
#[cfg(test)]
mod tests;
