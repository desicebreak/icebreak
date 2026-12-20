//! The seam between the transport and an Opus implementation.
//!
//! LiveKit carries audio only as Opus, so the seam is Opus-shaped: whole
//! 20 ms packets out of an encoder, packets (or a gap) into a decoder. The
//! transport owns framing, RTP timestamps and the audio-level header; the
//! codec only turns PCM into packets and back. [`OpusRs`] is the pure-Rust
//! default; another implementation (the one Discord's audio settles on, say)
//! goes in through [`ConnectOptions::audio_codecs`](crate::ConnectOptions).

use crate::Error;

/// Opus's clock: RTP timestamps of Opus always count 48 kHz samples.
pub(crate) const OPUS_CLOCK_HZ: u32 = 48_000;
/// Every packet this side sends holds 20 ms, as WebRTC's own encoder sends.
pub(crate) const FRAME_MS: u32 = 20;
/// The largest packet libopus recommends a buffer for.
const MAX_PACKET_BYTES: usize = 4_000;
/// The longest frame a packet can hold, 120 ms, in samples per channel at 48 kHz.
const MAX_FRAME_SAMPLES: usize = 5_760;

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

/// The pure-Rust Opus from the `opus-rs` crate.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpusRs;

impl AudioCodecs for OpusRs {
    fn encoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioEncoder>, Error> {
        let mut encoder = opus_rs::OpusEncoder::new(
            rate(sample_rate)?,
            usize::from(channels),
            opus_rs::Application::Voip,
        )
        .map_err(codec)?;
        // WebRTC's defaults for a voice track: 32 kb/s with in-band FEC, so
        // a lost packet is partly recovered from the next.
        encoder.bitrate_bps = 32_000;
        encoder.use_inband_fec = true;
        encoder.packet_loss_perc = 5;
        Ok(Box::new(OpusRsEncoder {
            encoder,
            frame_samples: (sample_rate * FRAME_MS / 1000) as usize,
        }))
    }

    fn decoder(&self, sample_rate: u32, channels: u16) -> Result<Box<dyn AudioDecoder>, Error> {
        let decoder =
            opus_rs::OpusDecoder::new(rate(sample_rate)?, usize::from(channels)).map_err(codec)?;
        Ok(Box::new(OpusRsDecoder {
            decoder,
            channels: usize::from(channels),
            frame_samples: (sample_rate * FRAME_MS / 1000) as usize,
            scratch: vec![0.0; MAX_FRAME_SAMPLES * usize::from(channels)],
        }))
    }
}

fn rate(sample_rate: u32) -> Result<i32, Error> {
    i32::try_from(sample_rate).map_err(|_| Error::Codec(format!("{sample_rate} Hz")))
}

fn codec(message: &'static str) -> Error {
    Error::Codec(message.to_owned())
}

struct OpusRsEncoder {
    encoder: opus_rs::OpusEncoder,
    frame_samples: usize,
}

impl AudioEncoder for OpusRsEncoder {
    fn encode(&mut self, pcm: &[i16], out: &mut Vec<u8>) -> Result<(), Error> {
        out.resize(MAX_PACKET_BYTES, 0);
        let written = self
            .encoder
            .encode_i16(pcm, self.frame_samples, out)
            .map_err(codec)?;
        out.truncate(written);
        Ok(())
    }
}

struct OpusRsDecoder {
    decoder: opus_rs::OpusDecoder,
    channels: usize,
    /// How much a lost packet conceals: one 20 ms frame.
    frame_samples: usize,
    /// opus-rs decodes to f32; reused for every packet.
    scratch: Vec<f32>,
}

impl AudioDecoder for OpusRsDecoder {
    fn decode(&mut self, packet: &[u8], out: &mut Vec<i16>) -> Result<(), Error> {
        let samples = if packet.is_empty() {
            let concealed = self.frame_samples * self.channels;
            self.decoder
                .decode(&[], self.frame_samples, &mut self.scratch[..concealed])
                .map_err(codec)?
        } else {
            self.decoder
                .decode(packet, MAX_FRAME_SAMPLES, &mut self.scratch)
                .map_err(codec)?
        };
        out.clear();
        out.extend(
            self.scratch[..samples * self.channels]
                .iter()
                .map(|&sample| (sample * 32_768.0).clamp(-32_768.0, 32_767.0) as i16),
        );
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
    fn opus_rs_round_trips_a_tone() {
        let mut encoder = OpusRs.encoder(OPUS_CLOCK_HZ, 1).unwrap();
        let mut decoder = OpusRs.decoder(OPUS_CLOCK_HZ, 1).unwrap();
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
