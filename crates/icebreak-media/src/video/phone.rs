//! Sound files on Android and iOS, whose libraries have no FFmpeg to read
//! them: rune-audio, Rune's decoder in Rust, decodes MP3, AAC, Ogg (Vorbis,
//! Opus), FLAC, WAV and WebM. It takes a whole file, so one plays once it has
//! downloaded, and its samples are held while it plays.

use std::io::Read;

use anyhow::{Context, Result, ensure};
use rune_audio::{DecodeLimits, decode_trimmed_with_limits};

/// The largest file read.
const MOST_FILE_BYTES: usize = 64 << 20;
/// The most its samples may take: about nine minutes of stereo at 44.1 kHz.
/// A longer sound doesn't play.
const MOST_SAMPLE_BYTES: usize = 192 << 20;
/// The frames each [`Sound::next`] gives, about 20 ms.
const CHUNK: usize = 1024;

/// A decoded sound, given out a chunk at a time.
pub(super) struct Sound {
    /// Interleaved samples.
    samples: Vec<f32>,
    pub(super) rate: u32,
    pub(super) channels: usize,
    /// The frames given out so far, and where the last chunk started.
    at: usize,
    from: usize,
}

impl Sound {
    pub(super) fn open(source: &mut impl Read) -> Result<Self> {
        let data = read_whole(source, MOST_FILE_BYTES)?;
        let limits = DecodeLimits {
            max_channels: 8,
            max_sample_rate: 192_000,
            max_bytes: MOST_SAMPLE_BYTES,
            ..DecodeLimits::default()
        };
        let audio = decode_trimmed_with_limits(&data, &limits)
            .inspect_err(|error| tracing::warn!(%error, "could not decode a sound"))
            .context("not a sound Icebreak can play")?
            .audio;
        let (rate, channels) = (audio.sample_rate(), usize::from(audio.channels()));
        ensure!(rate > 0 && channels > 0, "the file has no sound");
        Ok(Self {
            samples: audio.samples,
            rate,
            channels,
            at: 0,
            from: 0,
        })
    }

    fn frames(&self) -> usize {
        self.samples.len() / self.channels
    }

    fn time_ms(&self, frame: usize) -> u64 {
        frame as u64 * 1000 / u64::from(self.rate)
    }

    pub(super) fn duration_ms(&self) -> u64 {
        self.time_ms(self.frames())
    }

    /// Moves on to the next chunk and says when it plays; none at the end.
    pub(super) fn next(&mut self) -> Option<u64> {
        if self.at >= self.frames() {
            return None;
        }
        self.from = self.at;
        self.at = (self.at + CHUNK).min(self.frames());
        Some(self.time_ms(self.from))
    }

    /// The samples of the chunk [`Self::next`] moved to.
    pub(super) fn chunk(&self) -> &[f32] {
        &self.samples[self.from * self.channels..self.at * self.channels]
    }

    pub(super) fn seek(&mut self, time_ms: u64) {
        let frame = u128::from(time_ms) * u128::from(self.rate) / 1000;
        self.at = usize::try_from(frame).map_or(self.frames(), |frame| frame.min(self.frames()));
        self.from = self.at;
    }
}

/// All of `source`, up to `most` bytes. Unlike `read_to_end`, it gives up
/// on a read that was interrupted, as a download's is when its player stops:
/// trying again would spin until bytes that won't come.
fn read_whole(source: &mut impl Read, most: usize) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut piece = vec![0; 64 << 10];
    loop {
        let read = source
            .read(&mut piece)
            .context("could not read the sound")?;
        if read == 0 {
            return Ok(data);
        }
        ensure!(data.len() + read <= most, "the sound file is too large");
        data.extend_from_slice(&piece[..read]);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::video::Video;

    fn fixture(name: &str) -> Cursor<Vec<u8>> {
        Cursor::new(
            std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../testing/fixtures")
                    .join(name),
            )
            .unwrap(),
        )
    }

    /// The same files FFmpeg reads on desktop, to the same lengths.
    #[test]
    fn a_phone_decodes_the_sounds_desktop_plays() {
        for (name, seconds) in [("soundboard-tone.mp3", 0.5), ("voice-tone.ogg", 2.0)] {
            let mut video = Video::open_phone_sound(fixture(name)).unwrap();
            let length = video.duration_ms.unwrap() as f64 / 1000.0;
            assert!((length - seconds).abs() < 0.1, "{name} lasts {length} s");
            let (rate, channels) = video.sound.unwrap();
            let (mut frames, mut loudest, mut times) = (0, 0.0f32, vec![]);
            while let Some(time) = video.decode_sound().unwrap() {
                times.push(time.unwrap());
                let sound = video.sound();
                assert_eq!((sound.rate, sound.channels), (rate, channels));
                frames += sound.samples.len() / sound.channels;
                loudest = sound
                    .samples
                    .iter()
                    .fold(loudest, |most, s| most.max(s.abs()));
            }
            let heard = frames as f64 / f64::from(rate);
            assert!((heard - seconds).abs() < 0.1, "{name} gives {heard} s");
            assert!(loudest > 0.09, "{name} peaks at {loudest}");
            assert!(times.windows(2).all(|pair| pair[0] < pair[1]), "{name}");

            video.seek(250).unwrap();
            assert_eq!(video.decode_sound().unwrap(), Some(Some(250)), "{name}");
            video.seek(u64::MAX).unwrap();
            assert_eq!(video.decode_sound().unwrap(), None, "{name}");
        }
        assert!(Video::open_phone_sound(Cursor::new(b"not a sound".to_vec())).is_none());
    }

    #[test]
    fn reading_stops_at_an_interrupt_and_a_limit() {
        struct Interrupted;
        impl Read for Interrupted {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::Interrupted.into())
            }
        }
        assert!(read_whole(&mut Interrupted, 10).is_err());
        assert!(read_whole(&mut Cursor::new([0; 11]), 10).is_err());
        assert_eq!(read_whole(&mut Cursor::new([0; 10]), 10).unwrap().len(), 10);
    }
}
