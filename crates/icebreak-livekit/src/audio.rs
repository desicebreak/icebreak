//! The seam between the transport and an Opus implementation.
//!
//! LiveKit carries audio only as Opus, so the seam is Opus-shaped: whole
//! 20 ms packets out of an encoder. The transport owns framing, RTP
//! timestamps and the audio-level header; the codec only turns PCM into
//! packets. [`Ropus`], the ropus wrapper Discord's calls use, is the
//! default; another implementation goes in through
//! [`ConnectOptions::audio_codecs`](crate::ConnectOptions). Received audio
//! plays through `icebreak-opus`'s jitter buffer, which decodes with ropus.

use icebreak_opus::{Application, Encoder};

use crate::Error;

/// Opus's clock: RTP timestamps of Opus always count 48 kHz samples.
pub(crate) const OPUS_CLOCK_HZ: u32 = 48_000;
/// Every packet this side sends holds 20 ms, as WebRTC's own encoder sends.
pub(crate) const FRAME_MS: u32 = 20;
/// The largest packet libopus recommends a buffer for.
const MAX_PACKET_BYTES: usize = 4_000;

/// Makes the encoders a room's published audio tracks use.
pub trait AudioCodecs: Send + Sync {
    /// An encoder for interleaved 16-bit PCM at `sample_rate` with `channels`.
    fn encoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioEncoder>, Error>;
}

/// Turns 20 ms of PCM into one Opus packet.
pub trait AudioEncoder: Send {
    /// Encodes exactly 20 ms of interleaved PCM, replacing `out` with the packet.
    fn encode(&mut self, pcm: &[i16], out: &mut Vec<u8>) -> Result<(), Error>;
}

/// Opus through `icebreak-opus`, the ropus wrapper Discord's calls use too.
/// It runs at 48 kHz only, the rate calls capture and play at.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ropus;

/// WebRTC's bit rate for a voice track. The encoder adds in-band FEC, so a
/// lost packet is partly recovered from the next.
const VOICE_BITRATE: i32 = 32_000;
/// WebRTC's bit rate for stereo Opus: below it, Opus folds the channels
/// together.
const STEREO_BITRATE: i32 = 64_000;

impl AudioCodecs for Ropus {
    fn encoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioEncoder>, Error> {
        at_48_khz(sample_rate)?;
        // Stereo is a raw microphone, music as much as voice: tuned for any
        // audio, as Discord's.
        let encoder = if channels == 2 {
            Encoder::new(channels, Application::Audio, STEREO_BITRATE)
        } else {
            Encoder::new(channels, Application::Voice, VOICE_BITRATE)
        }
        .map_err(codec)?;
        Ok(Box::new(RopusEncoder(encoder)))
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
        let mut decoder = icebreak_opus::Decoder::new(1).unwrap();
        let pcm = tone(440.0, 960 * 10);
        let (mut packet, mut decoded, mut out) = (Vec::new(), Vec::new(), Vec::new());
        for frame in pcm.chunks(960) {
            encoder.encode(frame, &mut packet).unwrap();
            assert!(!packet.is_empty() && packet.len() < 400);
            out.resize(960, 0);
            assert_eq!(decoder.decode(&packet, &mut out, false).unwrap(), 960);
            decoded.extend_from_slice(&out);
        }
        // The codec's delay aside, the tone survives at about its level.
        assert!(audio_level(&decoded[960 * 5..]) > -20);
    }

    #[test]
    fn levels_follow_rfc_6464() {
        assert_eq!(audio_level(&[0; 960]), -127);
        assert_eq!(audio_level(&[i16::MAX; 960]), 0);
        let quiet = tone(440.0, 960);
        assert!((-22..=-10).contains(&audio_level(&quiet)));
    }
}
