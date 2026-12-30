//! Noise suppression for Discord voice's microphone, and the voice gate's
//! sensitivity. DeepFilterNet 3 takes out noise by default, keyboard clicks
//! included; RNNoise stays available to compare. Both work on 10 ms blocks at
//! 48 kHz, as the microphone does, two at a time: a call sends 20 ms. A quiet
//! microphone is lifted for DeepFilterNet, which hears speech best at a usual
//! level, and comes out at the level it had.
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

/// Which network takes out the microphone's noise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Suppressor {
    #[default]
    DeepFilterNet,
    RNNoise,
    /// Leaves the noise in; RNNoise still tells the gate which blocks are
    /// speech.
    Off,
}

/// How far the suppressor turns noise down. Less leaves some of the room in,
/// which can sound more natural. Below 20 dB, DeepFilterNet's leftover typing
/// got past the voice gate's level: at 12 dB the gate sent 81-86% of pauses
/// with typing, rather than 6.4% at full strength.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Strength {
    /// Takes out all the noise it can, and with it high-pitched giggles and
    /// breathy laughs, which DeepFilterNet takes for noise.
    Full,
    /// Sends about half of such a laugh, and as little typing in pauses as
    /// Full does.
    #[default]
    Medium,
    Light,
}

impl Strength {
    /// The attenuation limit, in dB.
    const fn limit(self) -> f32 {
        match self {
            Strength::Full => FULL,
            Strength::Medium => 30.0,
            Strength::Light => 20.0,
        }
    }
}

/// An attenuation limit of this many dB or more takes out all the noise the
/// network can.
const FULL: f32 = 100.0;

/// The quietest speech the voice gate sends unless changed, in RMS dBFS after
/// processing.
pub const DEFAULT_SENSITIVITY: f32 = -60.0;

static SUPPRESSOR: AtomicU8 = AtomicU8::new(0);
static LIMIT: AtomicU32 = AtomicU32::new(Strength::Medium.limit().to_bits());
static SENSITIVITY: AtomicU32 = AtomicU32::new(DEFAULT_SENSITIVITY.to_bits());
static DEREVERB: AtomicBool = AtomicBool::new(false);
static DECLICK: AtomicBool = AtomicBool::new(true);
static LIFTING: AtomicBool = AtomicBool::new(true);
static LIFT: AtomicU32 = AtomicU32::new(0);

/// Chooses the suppressor for every call; a call going on switches at its
/// next block.
pub fn set(suppressor: Suppressor) {
    SUPPRESSOR.store(suppressor as u8, Ordering::Relaxed);
}

/// The suppressor calls use now: none while the phone takes the noise out.
pub fn chosen() -> Suppressor {
    if crate::audio_io::phone_cleans() {
        return Suppressor::Off;
    }
    match SUPPRESSOR.load(Ordering::Relaxed) {
        1 => Suppressor::RNNoise,
        2 => Suppressor::Off,
        _ => Suppressor::DeepFilterNet,
    }
}

/// Sets how far every call's suppressor turns noise down; a call going on
/// takes it at its next block.
pub fn set_strength(strength: Strength) {
    set_limit(strength.limit());
}

/// Limits how far the suppressor turns noise down, in dB, by mixing some of
/// the microphone back in.
pub fn set_limit(decibels: f32) {
    LIMIT.store(decibels.to_bits(), Ordering::Relaxed);
}

#[cfg(feature = "processing")]
pub fn limit() -> f32 {
    f32::from_bits(LIMIT.load(Ordering::Relaxed))
}

/// Sets the quietest speech the voice gate sends in every call, in RMS dBFS
/// after processing; a call going on takes it at its next block.
pub fn set_sensitivity(decibels: f32) {
    SENSITIVITY.store(decibels.to_bits(), Ordering::Relaxed);
}

#[cfg(feature = "processing")]
pub fn sensitivity() -> f32 {
    f32::from_bits(SENSITIVITY.load(Ordering::Relaxed))
}

/// Takes a room's late reverb out of every call's microphone, before the
/// noise; a call going on takes it at its next block.
pub fn set_dereverb(on: bool) {
    DEREVERB.store(on, Ordering::Relaxed);
}

#[cfg(feature = "processing")]
pub fn dereverb() -> bool {
    DEREVERB.load(Ordering::Relaxed)
}

/// Takes what DeepFilterNet leaves of clicks out of every call's microphone,
/// as [`crate::declick`] does; on unless this says otherwise. A call going on
/// takes it at its next block.
pub fn set_declick(on: bool) {
    DECLICK.store(on, Ordering::Relaxed);
}

#[cfg(feature = "processing")]
pub(crate) fn declick() -> bool {
    DECLICK.load(Ordering::Relaxed)
}

/// Lifts a quiet microphone to the level DeepFilterNet hears speech best at,
/// before the network, and lowers its output as much; on unless this says
/// otherwise. A call going on lets its lift go, 10 dB a second.
pub fn set_lifting(on: bool) {
    LIFTING.store(on, Ordering::Relaxed);
}

#[cfg(feature = "processing")]
pub(crate) fn lifting() -> bool {
    LIFTING.load(Ordering::Relaxed)
}

/// The lift a call's microphone last had, in dB: 0 for a microphone that's
/// loud enough. The next call starts from it.
pub fn lift() -> f32 {
    f32::from_bits(LIFT.load(Ordering::Relaxed))
}

/// Sets the lift the next call's microphone starts from, in dB; a call going
/// on keeps its own.
pub fn set_lift(decibels: f32) {
    let decibels = if decibels.is_finite() { decibels } else { 0.0 };
    LIFT.store(decibels.max(0.0).to_bits(), Ordering::Relaxed);
}

#[cfg(feature = "processing")]
mod denoise;
#[cfg(feature = "processing")]
pub use denoise::{BLOCK, Denoiser, PAIR, Sent};

#[cfg(all(test, feature = "processing"))]
mod tests;
