//! The seam between the transport and an Opus implementation.
//!
//! LiveKit carries audio only as Opus, so the seam is Opus-shaped: whole
//! 20 ms packets out of an encoder, packets (or a gap) into a decoder. The
//! transport owns framing, RTP timestamps and the audio-level header; the
//! codec only turns PCM into packets and back. [`Ropus`], the ropus wrapper
//! Discord's calls use, is the default; another implementation goes in
//! through [`ConnectOptions::audio_codecs`](crate::ConnectOptions).

use icebreak_opus::{Application, Decoder, Encoder};

use crate::Error;

/// Opus's clock: RTP timestamps of Opus always count 48 kHz samples.
pub(crate) const OPUS_CLOCK_HZ: u32 = 48_000;
/// Every packet this side sends holds 20 ms, as WebRTC's own encoder sends.
pub(crate) const FRAME_MS: u32 = 20;
/// The largest packet libopus recommends a buffer for.
const MAX_PACKET_BYTES: usize = 4_000;
/// The longest frame a packet can hold, 120 ms, in samples per channel at 48 kHz.
const MAX_FRAME_SAMPLES: usize = 5_760;
/// One 20 ms frame, in samples per channel at 48 kHz.
const FRAME_SAMPLES: usize = 960;

/// Makes the encoders and decoders a room's audio tracks use.
pub trait AudioCodecs: Send + Sync {
    /// An encoder for interleaved 16-bit PCM at `sample_rate` with `channels`.
    fn encoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioEncoder>, Error>;
    /// A decoder producing interleaved 16-bit PCM at `sample_rate` with
    /// `channels`, whatever the sender encoded.
    fn decoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioDecoder>, Error>;
}

/// Turns 20 ms of PCM into one Opus packet.
pub trait AudioEncoder: Send {
    /// Encodes exactly 20 ms of interleaved PCM, replacing `out` with the packet.
    fn encode(&mut self, pcm: &[i16], out: &mut Vec<u8>) -> Result<(), Error>;
}

/// Turns Opus packets back into PCM.
pub trait AudioDecoder: Send {
    /// Decodes one packet, replacing `out` with interleaved PCM. An empty
    /// `packet` stands for one that never arrived, and is concealed.
    fn decode(&mut self, packet: &[u8], out: &mut Vec<i16>) -> Result<(), Error>;
}

/// Opus through `icebreak-opus`, the ropus wrapper Discord's calls use too.
/// It runs at 48 kHz only, the rate calls capture and play at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ropus;

/// WebRTC's bit rate for a voice track. The encoder adds in-band FEC, so a
/// lost packet is partly recovered from the next.
const VOICE_BITRATE: i32 = 32_000;

impl AudioCodecs for Ropus {
    fn encoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioEncoder>, Error> {
        at_48_khz(sample_rate)?;
        let encoder = Encoder::new(channels, Application::Voice, VOICE_BITRATE).map_err(codec)?;
        Ok(Box::new(RopusEncoder(encoder)))
    }

    fn decoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioDecoder>, Error> {
        at_48_khz(sample_rate)?;
        Ok(Box::new(RopusDecoder {
            decoder: Decoder::new(channels).map_err(codec)?,
            channels: usize::from(channels),
        }))
    }
}

fn at_48_khz(sample_rate: u32) -> Result<(), Error> {
    if sample_rate == OPUS_CLOCK_HZ {
        Ok(())
    } else {
        Err(Error::Codec(format!(
            "Opus here runs at 48 kHz, not {sample_rate} Hz"
        )))
    }
}

fn codec(error: anyhow::Error) -> Error {
    Error::Codec(error.to_string())
}

struct RopusEncoder(Encoder);

impl AudioEncoder for RopusEncoder {
    fn encode(&mut self, pcm: &[i16], out: &mut Vec<u8>) -> Result<(), Error> {
        out.resize(MAX_PACKET_BYTES, 0);
        let written = self.0.encode(pcm, out).map_err(codec)?;
        out.truncate(written);
        Ok(())
    }
}

struct RopusDecoder {
    decoder: Decoder,
    channels: usize,
}

impl AudioDecoder for RopusDecoder {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<i16>) -> Result<(), Error> {
        let samples = if packet.is_empty() {
            // A lost packet conceals one 20 ms frame.
            out.resize(FRAME_SAMPLES * self.channels, 0);
            self.decoder.conceal(out).map_err(codec)?
        } else {
            out.resize(MAX_FRAME_SAMPLES * self.channels, 0);
            self.decoder.decode(packet, out, false).map_err(codec)?
        };
        out.truncate(samples * self.channels);
        Ok(())
    }
}

/// The RFC 6464 audio level of a frame, in negative dBov (0 loudest, -127
/// silence), for the header LiveKit's active-speaker detection reads.
pub(crate) fn audio_level(pcm: &[i16]) -> i8 {
    if pcm.is_empty() {
        return -127;
    }
    let energy: f64 = pcm.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (energy / pcm.len() as f64).sqrt() / 32_768.0;
    if rms <= 0.0 {
        return -127;
    }
    (20.0 * rms.log10()).clamp(-127.0, 0.0).round() as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f32, samples: usize) -> Vec<i16> {
        (0..samples)
            .map(|i| {
                let t = i as f32 / OPUS_CLOCK_HZ as f32;
                ((t * frequency * std::f32::consts::TAU).sin() * 8_000.0) as i16
            })
            .collect()
    }

    #[test]
    fn ropus_round_trips_a_tone() {
        let mut encoder = Ropus.encoder(OPUS_CLOCK_HZ, 1).unwrap();
        let mut decoder = Ropus.decoder(OPUS_CLOCK_HZ, 1).unwrap();
        let pcm = tone(440.0, 960 * 10);
        let (mut packet, mut decoded, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for frame in pcm.chunks(960) {
            encoder.encode(frame, &mut packet).unwrap();
            assert!(!packet.is_empty() && packet.len() < 400);
            decoder.decode(&packet, &mut out).unwrap();
            assert_eq!(out.len(), 960);
            decoded.extend_from_slice(&out);
        }
        // The codec's delay aside, the tone survives at about its level.
        assert!(audio_level(&decoded[960 * 5..]) > -20);
        decoder.decode(&[], &mut out).unwrap();
        assert_eq!(out.len(), 960);
    }

    #[test]
    fn levels_follow_rfc_6464() {
        assert_eq!(audio_level(&[0; 960]), -127);
        assert_eq!(audio_level(&[i16::MAX; 960]), 0);
        let quiet = tone(440.0, 960);
        assert!((-22..=-10).contains(&audio_level(&quiet)));
    }
}
