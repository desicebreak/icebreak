//! A sound file, MP3, Ogg or WAV, as 48 kHz interleaved stereo: what
//! Discord's soundboard plays, and what a plugin's sound and recording are
//! read with where a WAV reader isn't enough.

use std::io::Cursor;

use anyhow::{Context, Result, bail};

use crate::{video::Video, video_player::Resampler};

/// A short sound is cut here. Discord takes soundboard sounds up to 5.2 s,
/// and a file that claims more can't fill the memory.
const LONGEST_SECONDS: usize = 6;

/// A short sound's file, such as an MP3 or an Ogg, as 48 kHz interleaved
/// stereo, cut after a few seconds.
pub fn decode(data: &[u8]) -> Result<Vec<i16>> {
    let longest = LONGEST_SECONDS * icebreak_audio::audio_io::RATE as usize * 2;
    let mut samples = Vec::new();
    stream(data, |piece| {
        samples.extend_from_slice(piece);
        samples.len() < longest
    })?;
    if samples.is_empty() {
        bail!("the sound is empty");
    }
    samples.truncate(longest);
    samples.shrink_to_fit();
    Ok(samples)
}

/// A sound's file decoded a piece at a time, each piece as 48 kHz interleaved
/// stereo handed to `each`, until the file ends or `each` says stop: what a
/// long sound plays from without being held whole.
pub fn stream(data: &[u8], mut each: impl FnMut(&[i16]) -> bool) -> Result<()> {
    let mut file = Video::open_sound(Cursor::new(data)).context("not a sound Icebreak can play")?;
    let (rate, channels) = file.sound.context("the file has no sound")?;
    let mut resampler = Resampler::new(rate, channels);
    let mut piece = Vec::new();
    while file.decode_sound()?.is_some() {
        let sound = file.sound();
        resampler.follow(sound.rate, sound.channels);
        piece.clear();
        piece.extend(
            resampler
                .run(sound.samples)
                .into_iter()
                .map(|sample| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16),
        );
        if !each(&piece) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../testing/fixtures")
                .join(name),
        )
        .unwrap()
    }

    #[test]
    fn decodes_mp3_and_ogg_to_48_khz_stereo() {
        // A 44.1 kHz mono MP3 and a 48 kHz mono Ogg Opus file, as Discord's
        // sounds come.
        for (name, seconds) in [("soundboard-tone.mp3", 0.5), ("voice-tone.ogg", 2.0)] {
            let samples = decode(&fixture(name)).unwrap();
            let length = samples.len() as f32 / 2.0 / icebreak_audio::audio_io::RATE as f32;
            assert!((length - seconds).abs() < 0.1, "{name} lasts {length} s");
            let loudest = samples
                .iter()
                .map(|sample| sample.unsigned_abs())
                .max()
                .unwrap();
            assert!(loudest > 3000, "{name} peaks at {loudest}");
        }
        assert!(decode(b"not a sound").is_err());
    }

    /// The osu! pack's MP3s carry a LAME tag of 576 samples of encoder
    /// delay and some padding. A browser (and FFmpeg) drops those and the
    /// decoder's own 529, so the key's attack is the sound's first
    /// millisecond, not its 25th; Icebreak plays the same samples.
    #[test]
    fn the_osu_packs_mp3_is_trimmed_as_a_browser_trims_it() {
        // 29 frames of 1,152 samples, less 576 + 529 at the start and 614 at
        // the end: 32,218 at 44.1 kHz, 35,067 at 48 kHz.
        for (name, frames) in [
            ("osu-key-press-1.mp3", 32_218),
            ("osu-key-delete.mp3", 11_728),
        ] {
            let decoded = decode(&fixture(&format!("keyboard-sounds/{name}"))).unwrap();
            let expected = frames * 48_000 / 44_100;
            assert!(
                (decoded.len() / 2).abs_diff(expected) <= 2,
                "{name}: {} frames, {expected} expected",
                decoded.len() / 2
            );
            let first = decoded
                .iter()
                .position(|sample| sample.unsigned_abs() > 100);
            assert!(
                first.is_some_and(|at| at / 2 < 48),
                "{name}: first sound at frame {:?}",
                first.map(|at| at / 2)
            );
        }
    }
}
