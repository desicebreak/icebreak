//! A sound file decoded into 48 kHz interleaved stereo and kept by its
//! contents, so the same file played again is only mixed in: what a plugin's
//! sound and a sound a plugin put in place of one of the app's play from.
//!
//! A WAV file is read here in any of the common codings; the MP3 and Ogg the
//! soundboard plays are read by the decoder [`set_decoder`] hands over.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError},
};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::audio_io::RATE;

mod wav;

/// The longest a plugin's sound may play. A sound longer than this is cut
/// where it is: a plugin is a notification, not a player.
pub const LONGEST_SECONDS: usize = 10;

/// The decoded sound one plugin keeps loaded with `audio.load`: 32 MiB, about
/// 17 sounds of the 10 seconds a sound may last, or thousands of clicks. Past
/// it, the plugin's least lately played sound is let go, and its name is an
/// error until it is loaded again. A memory bound, not a policy: the sounds
/// sit in the app's memory, decoded.
pub const MOST_LOADED_BYTES: usize = 32 << 20;

/// The decoded sounds kept for files played without `audio.load`, from every
/// plugin together, so the same bytes played again aren't decoded again: the
/// least lately played go past 32 MiB.
pub const MOST_KEPT_BYTES: usize = 32 << 20;

/// A file's SHA-256: what a decoded sound is kept by, and, written in hex,
/// the name `audio.load` gives it.
pub type Hash = [u8; 32];

/// A decoded sound kept.
pub struct Kept {
    pub samples: Arc<[i16]>,
    /// The plugins that loaded it, for whom it stays while they run.
    pub loaded_by: Vec<String>,
    /// When it was last played or loaded, as [`Cache::clock`] counts.
    pub used: u64,
}

#[derive(Default)]
pub struct Cache {
    pub kept: HashMap<Hash, Kept>,
    clock: u64,
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

pub fn cache() -> std::sync::MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn hash(data: &[u8]) -> Hash {
    Sha256::digest(data).into()
}

#[cfg(feature = "plugins")]
pub fn name(hash: &Hash) -> String {
    use std::fmt::Write;
    hash.iter()
        .fold(String::with_capacity(64), |mut name, byte| {
            let _ = write!(name, "{byte:02x}");
            name
        })
}

#[cfg(feature = "plugins")]
pub fn named(sound: &str) -> Option<Hash> {
    if sound.len() != 64 || !sound.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut hash = [0u8; 32];
    for (at, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&sound[at * 2..at * 2 + 2], 16).ok()?;
    }
    Some(hash)
}

impl Cache {
    pub fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Lets the least lately played go: each plugin's loaded sounds past
    /// [`MOST_LOADED_BYTES`], then the sounds no plugin loaded past
    /// [`MOST_KEPT_BYTES`].
    pub fn trim(&mut self) {
        let size = |kept: &Kept| kept.samples.len() * 2;
        let mut plugins: Vec<String> = self
            .kept
            .values()
            .flat_map(|kept| kept.loaded_by.iter().cloned())
            .collect();
        plugins.sort();
        plugins.dedup();
        for plugin in plugins {
            let mut own: Vec<(u64, Hash, usize)> = self
                .kept
                .iter()
                .filter(|(_, kept)| kept.loaded_by.contains(&plugin))
                .map(|(hash, kept)| (kept.used, *hash, size(kept)))
                .collect();
            own.sort_unstable();
            let mut total: usize = own.iter().map(|(_, _, size)| size).sum();
            for (_, hash, size) in own {
                if total <= MOST_LOADED_BYTES {
                    break;
                }
                if let Some(kept) = self.kept.get_mut(&hash) {
                    kept.loaded_by.retain(|by| *by != plugin);
                }
                total -= size;
            }
        }
        let mut loose: Vec<(u64, Hash, usize)> = self
            .kept
            .iter()
            .filter(|(_, kept)| kept.loaded_by.is_empty())
            .map(|(hash, kept)| (kept.used, *hash, size(kept)))
            .collect();
        loose.sort_unstable();
        let mut total: usize = loose.iter().map(|(_, _, size)| size).sum();
        for (_, hash, size) in loose {
            if total <= MOST_KEPT_BYTES {
                break;
            }
            self.kept.remove(&hash);
            total -= size;
        }
    }
}

/// `data` decoded, from the cache when the same bytes were decoded before,
/// and kept there, loaded for `plugin` when it is given.
pub fn kept(data: &[u8], plugin: Option<&str>) -> Result<(Hash, Arc<[i16]>)> {
    let hash = hash(data);
    let found = {
        let mut cache = cache();
        let used = cache.tick();
        cache.kept.get_mut(&hash).map(|kept| {
            kept.used = used;
            kept.samples.clone()
        })
    };
    // Decoded with the cache let go, so one plugin's long file doesn't hold
    // up another's click.
    let samples = match found {
        Some(samples) => samples,
        None => Arc::from(decode(data)?),
    };
    let mut cache = cache();
    let used = cache.tick();
    let kept = cache.kept.entry(hash).or_insert_with(|| Kept {
        samples: samples.clone(),
        loaded_by: Vec::new(),
        used,
    });
    if let Some(plugin) = plugin
        && !kept.loaded_by.iter().any(|by| by == plugin)
    {
        kept.loaded_by.push(plugin.to_owned());
    }
    cache.trim();
    Ok((hash, samples))
}

/// A sound file decoded into 48 kHz interleaved stereo, kept by its contents
/// so the same file played again is only mixed in: what a sound a plugin put
/// in place of one of the app's plays from too.
pub fn decoded(data: &[u8]) -> Result<Arc<[i16]>> {
    kept(data, None).map(|(_, samples)| samples)
}

/// Decodes a sound file into 48 kHz interleaved stereo.
pub fn decode(data: &[u8]) -> Result<Vec<i16>> {
    let samples = if data.starts_with(b"RIFF") {
        match wav::decode(data) {
            Ok(Some(samples)) => samples,
            // A WAV coded in a way only the media stack reads (ADPCM, GSM
            // ...), as a browser reads it through FFmpeg.
            Ok(None) => other(data)
                .context("this WAV file's sound is coded in a way Icebreak doesn't read")?,
            Err(error) => return Err(error),
        }
    } else {
        other(data)?
    };
    if samples.is_empty() {
        bail!("the sound is empty");
    }
    Ok(cut(samples))
}

/// What decodes a sound file that isn't a WAV, which this crate has no
/// decoder for: the soundboard's, which is how a soundboard sound, an MP3 or
/// an Ogg becomes what the speakers take. FFmpeg's MP3 reader trims the
/// encoder's delay and padding its LAME or Xing header gives, as a browser's
/// does.
pub type Decoder = fn(&[u8]) -> Result<Vec<i16>>;

static OTHER: OnceLock<Decoder> = OnceLock::new();

/// Reads the files that aren't WAVs with `decoder` from now on. Without one
/// (a build with no media stack), only WAV files read.
pub fn set_decoder(decoder: Decoder) {
    let _ = OTHER.set(decoder);
}

/// A sound file that isn't a WAV: whatever the media decoder reads.
fn other(data: &[u8]) -> Result<Vec<i16>> {
    match OTHER.get() {
        Some(decoder) => decoder(data),
        None => bail!("this build reads only WAV files: it carries no other sound decoder"),
    }
}

/// A sound's samples, cut where [`LONGEST_SECONDS`] ends.
fn cut(mut samples: Vec<i16>) -> Vec<i16> {
    let longest = LONGEST_SECONDS * RATE as usize * 2;
    if samples.len() > longest {
        samples.truncate(longest);
    }
    samples
}
