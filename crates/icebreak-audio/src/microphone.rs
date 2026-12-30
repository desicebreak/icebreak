//! A call's microphone chain, as Discord's calls and Matrix's on the
//! pure-Rust engine both run it, 10 ms blocks of mono 48 kHz at a time:
//! WebRTC's echo cancellation and high-pass filter ([`crate::apm`]), the
//! room's reverb out if asked ([`crate::dereverb`]), noise suppression,
//! which also tells speech ([`crate::noise`]: DeepFilterNet, RNNoise or
//! none), WebRTC's gain control, the level the gate hears at the
//! microphone's volume, Icebreak's leveling and volume
//! ([`crate::leveling`]), then the voice gate, or the push-to-talk and
//! push-to-mute keys ([`keys`]). [`Raw`] is the microphone as it comes, for
//! when the voice settings turn processing off; [`boost`] comes before
//! either, and [`Pace`] says when the suppressor must run lightly to keep
//! up. [`Chain`] runs them in that order 20 ms at a time, as a call's
//! microphone thread does. The settings are the process's, as the voice
//! settings set them.

use crate::apm::{Apm, ECHO_DELAY_MS, SAMPLE_RATE};
use crate::noise::{BLOCK, Denoiser, PAIR, Sent};

mod chain;
mod gate;
#[cfg(all(test, feature = "discord"))]
mod measure;
mod pace;

pub use chain::Chain;
pub use gate::{BEFORE_OPENING, Gate};
pub use pace::Pace;

/// The microphone's processing, block by block: WebRTC cancels echo and
/// filters out rumble, the chosen suppressor takes out noise and hears
/// speech, WebRTC controls the gain of what's left, and Icebreak levels it and
/// sets its volume. The gate decides what's sent.
pub struct Processing {
    echo: Apm,
    /// Takes out the room's reverb while asked to.
    dereverb: Option<crate::dereverb::Dereverb>,
    pub denoiser: Denoiser,
    gain: Apm,
    leveler: crate::leveling::Leveler,
    pub gate: Gate,
    /// Sends instead of the gate in push-to-talk.
    pub talk: crate::push_to_talk::Talk,
    /// A local microphone test is audible without a transmit key.
    pub preview: bool,
    /// The last block's level as the gate heard it, in RMS dBFS.
    pub level: f32,
    samples: [[f32; BLOCK]; PAIR],
    /// The blocks a pair sends, and how many of them each block of the pair
    /// sent.
    sent: Vec<[f32; BLOCK]>,
    pub sent_by: [usize; PAIR],
}

impl Processing {
    /// Takes up `denoiser` if it's the suppressor chosen. The echo
    /// canceller hears the speakers in `speaker_channels`.
    pub fn new(speaker_channels: u16, denoiser: Option<Denoiser>) -> Self {
        let mut echo = Apm::echo(speaker_channels);
        echo.set_stream_delay_ms(ECHO_DELAY_MS);
        let chosen = crate::noise::chosen();
        Self {
            echo,
            dereverb: None,
            denoiser: denoiser
                .filter(|denoiser| denoiser.suppressor() == chosen)
                .unwrap_or_else(|| Denoiser::new(chosen, crate::noise::limit())),
            gain: Apm::gain(),
            leveler: crate::leveling::Leveler::default(),
            gate: Gate::default(),
            talk: crate::push_to_talk::Talk::default(),
            preview: false,
            level: f32::NEG_INFINITY,
            samples: [[0.0; BLOCK]; PAIR],
            sent: Vec::with_capacity(BEFORE_OPENING + PAIR),
            sent_by: [0; PAIR],
        }
    }

    /// Notes what the speakers played, for echo cancellation.
    pub fn played(&mut self, frame: &[i16]) {
        self.echo.render(frame);
    }

    /// Cancels the echo in 10 ms of mono microphone, in place, as it's
    /// read, between what the speakers played before and after it. Where the
    /// phone cancels it, there's none left to.
    pub fn hear(&mut self, block: &mut [i16]) {
        if !crate::audio_io::phone_cleans() {
            self.echo.capture(block);
        }
    }

    /// Processes two blocks of mono microphone that [`Self::hear`] took, in
    /// place, and returns the blocks to send, as f32 in full scale: none
    /// while the gate is shut, or in push-to-talk while the key is up. Push
    /// to talk and push to mute go by the key as the pair comes, and send
    /// both blocks or neither, so what's sent starts and ends with a whole
    /// pair, as the call's 20 ms frames do. `lightly`, the suppressor does
    /// only what it must, to catch up ([`Pace`]).
    pub fn pair(&mut self, blocks: &mut [[i16; BLOCK]; PAIR], lightly: bool) -> &[[f32; BLOCK]] {
        let chosen = crate::noise::chosen();
        if self.denoiser.suppressor() != chosen {
            tracing::info!(?chosen, "Discord microphone switches noise suppression");
            self.denoiser = Denoiser::new(chosen, crate::noise::limit());
        }
        self.denoiser.limit(crate::noise::limit());
        let dereverb = crate::noise::dereverb();
        if !dereverb {
            self.dereverb = None;
        }
        for (samples, block) in self.samples.iter_mut().zip(blocks.iter()) {
            for (value, sample) in samples.iter_mut().zip(block) {
                *value = f32::from(*sample);
            }
            if dereverb {
                self.dereverb
                    .get_or_insert_with(crate::dereverb::Dereverb::new)
                    .block(samples);
            }
        }
        let talking = keys(&mut self.talk);
        let sent = match talking {
            None => Sent::Gated,
            Some(true) => Sent::Always,
            // DeepFilterNet silences unsent audio internally. The local
            // preview must remain audible while the transmit key is up.
            Some(false) if self.preview => Sent::Always,
            Some(false) => Sent::Never,
        };
        let speech = self.denoiser.pair(&mut self.samples, sent, lightly);
        self.gate.sensitivity = crate::noise::sensitivity();
        self.sent.clear();
        for (((block, samples), speech), sent_by) in blocks
            .iter_mut()
            .zip(&mut self.samples)
            .zip(speech)
            .zip(&mut self.sent_by)
        {
            for (sample, value) in block.iter_mut().zip(samples.iter()) {
                *sample = value.clamp(-32768.0, 32767.0) as i16;
            }
            self.gain.capture(block);
            // The gate hears the voice at its volume, as it's sent, but
            // before leveling, which could lift noise past it.
            let volume = crate::volume::microphone();
            let level = decibels(block) + 20.0 * volume.log10();
            self.level = level;
            for (value, sample) in samples.iter_mut().zip(block.iter()) {
                *value = f32::from(*sample);
            }
            self.leveler
                .process(samples, SAMPLE_RATE, crate::leveling::enabled(), volume);
            if self.preview {
                for (sample, value) in block.iter_mut().zip(samples.iter()) {
                    *sample = value.clamp(-32768.0, 32767.0) as i16;
                }
            }
            for value in samples.iter_mut() {
                *value /= 32768.0;
            }
            let sent = match talking {
                Some(sending) => self.gate.pass(samples, sending),
                None => self.gate.block(samples, level, speech),
            };
            *sent_by = sent.len();
            self.sent.extend_from_slice(sent);
        }
        &self.sent
    }
}

/// What the keys say of a pair: `Some(true)` sends it, `Some(false)` doesn't,
/// and `None` leaves it to the voice gate. Push to talk sends while its key
/// is down and for the release delay after; a push-to-mute key held sends
/// nothing in either mode.
pub fn keys(talk: &mut crate::push_to_talk::Talk) -> Option<bool> {
    let muting = crate::push_to_talk::muting();
    if crate::push_to_talk::on() {
        let (held, delay) = (
            crate::push_to_talk::held(),
            crate::push_to_talk::release_delay_ms(),
        );
        // Each block counts toward the release delay.
        let talking = [(); PAIR].map(|()| talk.block(held, delay));
        Some(talking.contains(&true) && !muting)
    } else {
        muting.then_some(false)
    }
}

/// Raises a block of the microphone by `gain`, clipping at full scale, as
/// the boost does before anything else hears it.
pub fn boost(block: &mut [i16], gain: f32) {
    if gain == 1.0 {
        return;
    }
    for sample in block {
        *sample = (f32::from(*sample) * gain).clamp(-32768.0, 32767.0) as i16;
    }
}

/// The raw microphone: sent as it comes, mono or interleaved stereo, at its
/// volume and no more, while the keys allow. Nothing listens for speech, so
/// in voice activity it's always sent.
#[derive(Default)]
pub struct Raw {
    pub talk: crate::push_to_talk::Talk,
    /// The last pair's level, in RMS dBFS at its volume.
    pub level: f32,
    /// What the last pair sends, in full scale.
    pub samples: Vec<f32>,
}

impl Raw {
    /// Takes a pair of 10 ms blocks, interleaved, and returns them to send
    /// as the keys say, or with the key up too for the mic test's
    /// `preview`.
    pub fn take(&mut self, pair: &[i16], preview: bool) -> Option<&[f32]> {
        let sending = keys(&mut self.talk).unwrap_or(true) || preview;
        self.pair(pair, sending, crate::volume::microphone())
    }

    /// The pair at `volume`, in full scale, if `sending`.
    pub fn pair(&mut self, pair: &[i16], sending: bool, volume: f32) -> Option<&[f32]> {
        self.level = decibels(pair) + 20.0 * volume.log10();
        self.samples.clear();
        self.samples.extend(
            pair.iter()
                .map(|sample| (f32::from(*sample) * volume / 32768.0).clamp(-1.0, 1.0)),
        );
        sending.then_some(&self.samples[..])
    }
}

/// RMS level in dBFS.
pub fn decibels(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return -100.0;
    }
    let power = samples
        .iter()
        .map(|sample| (f32::from(*sample) / 32768.0).powi(2))
        .sum::<f32>()
        / samples.len() as f32;
    10.0 * power.max(1e-10).log10()
}

#[cfg(test)]
mod tests;
