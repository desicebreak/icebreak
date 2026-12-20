//! A plugin's own sound, and its words through the OS's speech.
//!
//! A plugin's sound plays as a browser plays an `Audio` element, which is what
//! the plugins ported here handed theirs to: decoded once and kept by its
//! contents ([`decoded`], and [`load`] for a sound a plugin names and plays
//! again), then mixed into one stream of the speakers that every plugin's
//! sounds share ([`mixer`]), so a sound per key press starts within a few
//! milliseconds and as many overlap as come. Nothing on the interface thread
//! waits for a sound to play.
//!
//! The sound is whatever the plugin brings: a WAV file read here in any of the
//! common codings, and, in a build with Discord's media stack, the MP3 and Ogg
//! the soundboard plays too. Speech is the operating system's own voice, so
//! there is nothing to ship and nothing to configure: `spd-say` on the desktop
//! Linux uses, `say` on macOS, and SAPI through PowerShell on Windows.

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
use std::process::{Command, Stdio};
use std::sync::Arc;

use anyhow::{Context, Result, bail};

use icebreak_audio::audio_io::{Output, RATE};
#[cfg(test)]
use icebreak_audio::sounds::decoded::{Cache, Kept};
pub use icebreak_audio::sounds::decoded::{LONGEST_SECONDS, MOST_LOADED_BYTES};
use icebreak_audio::sounds::decoded::{cache, name, named};

mod mixer;

/// Lets the sound decoder read what a WAV reader doesn't (an MP3, an Ogg, a
/// WAV coded unusually) with the soundboard's decoder, which `icebreak-audio`
/// has no stack for. Every way in here goes through it first.
fn media_decoder() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        icebreak_audio::sounds::decoded::set_decoder(icebreak_discord_voice::soundboard::decode);
    });
}

/// Decodes a sound file into 48 kHz interleaved stereo.
pub fn decode(data: &[u8]) -> Result<Vec<i16>> {
    media_decoder();
    icebreak_audio::sounds::decoded::decode(data)
}

/// A sound file decoded into 48 kHz interleaved stereo, kept by its contents
/// so the same file played again is only mixed in.
pub fn decoded(data: &[u8]) -> Result<Arc<[i16]>> {
    media_decoder();
    icebreak_audio::sounds::decoded::decoded(data)
}

fn kept(
    data: &[u8],
    plugin: Option<&str>,
) -> Result<(icebreak_audio::sounds::decoded::Hash, Arc<[i16]>)> {
    media_decoder();
    icebreak_audio::sounds::decoded::kept(data, plugin)
}

/// The most a plugin may hand over as speech, in characters, so `audio.speak`
/// cannot read a book aloud with one call.
pub const MAX_SPEECH_CHARS: usize = 1_000;

/// What `audio.load` answers: the sound's name for `audio.play`, and how long
/// it plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    pub sound: String,
    pub duration_ms: u64,
}

/// Decodes a plugin's sound and keeps it for the plugin, which then plays it
/// by the name this answers, as a browser's `Audio` with `preload` loads its
/// file before the first play.
pub fn load(plugin: &str, data: &[u8]) -> Result<Loaded> {
    let (hash, samples) = kept(data, Some(plugin))?;
    Ok(Loaded {
        sound: name(&hash),
        duration_ms: (samples.len() / 2) as u64 * 1_000 / u64::from(RATE),
    })
}

/// A sound file, played at `volume` from [`icebreak_audio::sounds::gain`], as it is
/// when that is absent.
///
/// The sound is decoded before this answers (unless the same bytes were),
/// so a plugin is told when what it brought isn't a sound Icebreak can play;
/// nothing waits for it to end.
pub fn play(plugin: &str, data: &[u8], volume: Option<u8>) -> Result<()> {
    let samples = decoded(data)?;
    start(plugin, samples, volume)
}

/// A sound [`load`] kept for `plugin`, by the name it answered.
pub fn play_loaded(plugin: &str, sound: &str, volume: Option<u8>) -> Result<()> {
    let samples = named(sound).and_then(|hash| {
        let mut cache = cache();
        let used = cache.tick();
        cache
            .kept
            .get_mut(&hash)
            .filter(|kept| kept.loaded_by.iter().any(|by| by == plugin))
            .map(|kept| {
                kept.used = used;
                kept.samples.clone()
            })
    });
    let Some(samples) = samples else {
        bail!("`{sound}` isn't a sound this plugin has loaded: `audio.load` it again");
    };
    start(plugin, samples, volume)
}

fn start(plugin: &str, samples: Arc<[i16]>, volume: Option<u8>) -> Result<()> {
    let gain = icebreak_audio::sounds::gain(volume.unwrap_or(100));
    if gain <= 0.0 {
        return Ok(());
    }
    mixer::start(plugin, samples, gain)
}

/// A plugin that stopped: its sounds stop, as a page's do when it goes, and
/// what it loaded is let go.
pub fn forget(plugin: &str) {
    mixer::stop(plugin);
    let mut cache = cache();
    for kept in cache.kept.values_mut() {
        kept.loaded_by.retain(|by| by != plugin);
    }
    cache.trim();
}

/// Which listen-back plays now: each new one, and each stop, counts it on,
/// and a playing one that sees it move stops at its next piece.
static LISTENING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Plays one of a plugin's recordings to its end on the default output, so
/// the person hears it before it is sent (`microphone.play`), at `volume`
/// from 0 to 100. One plays at a time: a new one stops the last.
///
/// Unlike a plugin's sound it isn't cut at [`LONGEST_SECONDS`], and it isn't
/// held whole: an Opus recording is decoded a piece at a time as it plays,
/// and a WAV one is read a piece at a time from what Icebreak wrote.
pub fn play_recording(path: &std::path::Path, volume: Option<u8>) -> Result<()> {
    use std::sync::atomic::Ordering;
    let data = std::fs::read(path).context("the recording is gone")?;
    let gain = icebreak_audio::sounds::gain(volume.unwrap_or(100));
    let turn = LISTENING.fetch_add(1, Ordering::Relaxed) + 1;
    if !data.starts_with(b"RIFF") && !cfg!(feature = "discord") {
        bail!("this build plays back only WAV recordings: it carries no Opus decoder");
    }
    std::thread::Builder::new()
        .name("icebreak-plugin-listen".into())
        .spawn(move || {
            let played = (|| -> Result<()> {
                let mut output = Output::<i16>::open(None, "Plugin recording", RATE, 2, None)
                    .context("no speakers")?;
                let mut write = |piece: &[i16]| -> bool {
                    if LISTENING.load(Ordering::Relaxed) != turn {
                        return false;
                    }
                    let loud: Vec<i16> = piece
                        .iter()
                        .map(|sample| (f32::from(*sample) * gain) as i16)
                        .collect();
                    output.write(&loud).is_ok()
                };
                if data.starts_with(b"RIFF") {
                    // Icebreak's own 16-bit mono WAV: past its header, each
                    // sample twice for the two channels.
                    for frame in data
                        .get(44..)
                        .unwrap_or_default()
                        .chunks(RATE as usize / 50 * 2)
                    {
                        let stereo: Vec<i16> = frame
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .flat_map(|pair| {
                                let sample = i16::from_le_bytes([pair[0], pair[1]]);
                                [sample, sample]
                            })
                            .collect();
                        if !write(&stereo) {
                            break;
                        }
                    }
                } else {
                    stream_other(&data, &mut write)?;
                }
                output.drain().context("could not finish playing")?;
                Ok(())
            })();
            if let Err(error) = played {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "could not play a plugin's recording"
                );
            }
        })
        .context("could not start the recording's thread")?;
    Ok(())
}

/// Stops the recording `play_recording` plays, if one does.
pub fn stop_recording_playback() {
    LISTENING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(feature = "discord")]
fn stream_other(data: &[u8], each: &mut impl FnMut(&[i16]) -> bool) -> Result<()> {
    icebreak_discord_voice::soundboard::stream(data, each)
}

#[cfg(not(feature = "discord"))]
fn stream_other(_data: &[u8], _each: &mut impl FnMut(&[i16]) -> bool) -> Result<()> {
    bail!("this build reads only WAV files: it carries no other sound decoder")
}

/// Says `text` in the operating system's own voice.
///
/// The text is never handed to a shell: it is one argument of the program, or,
/// where the program takes a script, a file the script reads. So nothing a
/// plugin writes can become a command.
/// How the words are said: a voice the system has, by name, a pace in percent
/// of the system's own (50 to 200), and a loudness from 0 to 100.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Voice {
    pub name: Option<String>,
    pub rate: Option<u16>,
    pub volume: Option<u8>,
}

impl Voice {
    /// The voice's name, if it is one a speech program can be handed as one
    /// argument: letters, digits, spaces, `-`, `_`, `.` and `+`, at most 64.
    fn checked_name(&self) -> Result<Option<&str>> {
        let Some(name) = self
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            return Ok(None);
        };
        if name.chars().count() > 64
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '+'))
        {
            bail!("`{name}` isn't the name of a voice");
        }
        Ok(Some(name))
    }

    /// The pace, held to half and twice the system's.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn rate(&self) -> Option<u16> {
        self.rate.map(|rate| rate.clamp(50, 200))
    }

    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn volume(&self) -> Option<u8> {
        self.volume.map(|volume| volume.min(100))
    }
}

pub fn speak(text: &str, voice: &Voice) -> Result<()> {
    let text = text.trim();
    if text.is_empty() {
        bail!("there is nothing to say");
    }
    if text.chars().count() > MAX_SPEECH_CHARS {
        bail!("speech is at most {MAX_SPEECH_CHARS} characters");
    }
    voice.checked_name()?;
    let mut child = speech(format!("{text} "), voice)?;
    // Reaped by a thread, so no finished child is left behind and nothing here
    // waits on the one speaking.
    std::thread::Builder::new()
        .name("icebreak-plugin-speech".into())
        .spawn(move || {
            if let Err(error) = child.wait() {
                tracing::warn!(%error, "the speech program could not be waited for");
            }
        })
        .context("could not start the speech thread")?;
    Ok(())
}

/// The OS's speech program, given the words to say.
#[cfg(target_os = "linux")]
fn speech(text: String, voice: &Voice) -> Result<std::process::Child> {
    let mut command = Command::new("spd-say");
    if let Some(name) = voice.checked_name()? {
        command.arg("-y").arg(name);
    }
    // spd-say's pace and loudness run from -100 to 100, 0 being the default:
    // twice as fast is 100, half as fast -100.
    if let Some(rate) = voice.rate() {
        let rate = i32::from(rate);
        let scaled = if rate >= 100 {
            rate - 100
        } else {
            (rate - 100) * 2
        };
        command.arg("-r").arg(scaled.to_string());
    }
    if let Some(volume) = voice.volume() {
        command
            .arg("-i")
            .arg((i32::from(volume) * 2 - 100).to_string());
    }
    let started = command
        .arg("--")
        .arg(text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("the speech dispatcher, `spd-say`, isn't on this computer")?;
    Ok(started)
}

#[cfg(target_os = "macos")]
fn speech(text: String, voice: &Voice) -> Result<std::process::Child> {
    let mut command = Command::new("say");
    if let Some(name) = voice.checked_name()? {
        command.arg("-v").arg(name);
    }
    // `say` paces in words a minute, about 175 by default.
    if let Some(rate) = voice.rate() {
        command
            .arg("-r")
            .arg((175 * u32::from(rate) / 100).to_string());
    }
    // Its loudness is an embedded command before the words.
    let text = match voice.volume() {
        Some(volume) => format!("[[volm {:.2}]] {text}", f32::from(volume) / 100.0),
        None => text,
    };
    let started = command
        .arg(text)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("macOS's `say` couldn't be started")?;
    Ok(started)
}

/// Windows speaks through SAPI, whose PowerShell call is a script: the words go
/// in a file the script reads, so nothing a plugin writes is ever parsed as
/// part of it.
#[cfg(target_os = "windows")]
fn speech(text: String, voice: &Voice) -> Result<std::process::Child> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "icebreak-speech-{}-{}.txt",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, text.as_bytes()).context("could not write the words to say")?;
    // The voice, pace and loudness go as variables the script reads, so
    // nothing a plugin chose is parsed as part of it. SAPI paces from -10 to
    // 10, 0 being the default.
    const SCRIPT: &str = "Add-Type -AssemblyName System.Speech; $speech = New-Object \
                          System.Speech.Synthesis.SpeechSynthesizer; \
                          if ($env:ICEBREAK_VOICE) { $speech.SelectVoice($env:ICEBREAK_VOICE) }; \
                          if ($env:ICEBREAK_RATE) { $speech.Rate = [int]$env:ICEBREAK_RATE }; \
                          if ($env:ICEBREAK_VOLUME) { $speech.Volume = [int]$env:ICEBREAK_VOLUME }; \
                          $speech.Speak([IO.File]::ReadAllText($env:ICEBREAK_SPEECH))";
    let mut command = Command::new("powershell");
    if let Some(name) = voice.checked_name()? {
        command.env("ICEBREAK_VOICE", name);
    }
    if let Some(rate) = voice.rate() {
        let rate = i32::from(rate);
        let scaled = if rate >= 100 {
            (rate - 100) / 10
        } else {
            (rate - 100) / 5
        };
        command.env("ICEBREAK_RATE", scaled.to_string());
    }
    if let Some(volume) = voice.volume() {
        command.env("ICEBREAK_VOLUME", volume.to_string());
    }
    let started = command
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("ICEBREAK_SPEECH", &path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("PowerShell, which speaks on Windows, couldn't be started");
    if started.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    started
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn speech(_text: String, _voice: &Voice) -> Result<std::process::Child> {
    bail!("this system has no speech Icebreak knows how to ask")
}

#[cfg(test)]
mod tests;
