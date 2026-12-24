//! The denoisers: DeepFilterNet 3 and RNNoise on 10 ms blocks, and the lifting
//! of a quiet microphone.

use df::tract::{DfParams, DfTract, RuntimeParams};
use ndarray::{ArrayView2, ArrayViewMut2};

use super::Suppressor;

/// 10 ms at 48 kHz: both networks' frame.
pub const BLOCK: usize = 480;
const _: () = assert!(BLOCK == nnnoiseless::DenoiseState::FRAME_SIZE);
/// Blocks the denoiser takes at once: a call's 20 ms frame. DeepFilterNet
/// runs its networks once for both, which took its time per 10 ms from
/// 188 us to 143 us. A call sends only whole frames, so the first block
/// waited for the second anyway.
pub const PAIR: usize = 2;

/// Samples come in 16-bit range, as WebRTC processes them; DeepFilterNet
/// works in full scale.
const FULL_SCALE: f32 = 32768.0;

/// DeepFilterNet's estimate of a block's speech-to-noise ratio, in dB,
/// from which the block counts as speech. It runs from -15 for silence to
/// 35. Lower, keyboards opened the gate in pauses; higher, quiet speech
/// sometimes didn't.
const SPEECH_SNR: f32 = 5.0;
/// DeepFilterNet's speech-to-noise estimate below which a block is only
/// noise, in dB, and how many such blocks in a row make a pause. In a
/// pause, while the voice gate decides what's sent, its two decoders, two
/// thirds of its work, don't run and the block's gains are zero, until a
/// block isn't noise. 500 ms is past the
/// voice gate's hold, so what the gate sends after speech is processed in
/// full. Skipping them from the first such block took the wideband PESQ
/// of what the gate sent over hiss from 3.00 to 2.62.
const NOISE_ONLY: f32 = -10.0;
const PAUSE: u32 = 50;
/// The highest speech-to-noise estimate, in dB, at which DeepFilterNet
/// still runs both its stages, the top of its range.
const GAINS_UP_TO: f32 = 35.0;
/// RNNoise's probability from which a block counts as speech.
const SPEECH_PROBABILITY: f32 = 0.6;

/// Where the lift puts the loudest tenth of the blocks DeepFilterNet
/// takes for speech, in RMS dBFS. Over the comparison's mixes, whose
/// speech is at -26 dBFS, that tenth starts between -21 and -19, whatever
/// the noise; the mean of the same blocks runs from -26 to -23 and their
/// median from -33 to -25.
const LIFT_TO: f32 = -20.0;
/// The most a microphone is lifted, in dB. DeepFilterNet takes no block
/// for speech once speech is at -50 dBFS over typing, so nothing tells a
/// quieter microphone's level.
const MOST_LIFT: f32 = 24.0;
/// The least: a microphone that wants less stays as it is, to the bit.
const LEAST_LIFT: f32 = 3.0;
/// How far the lift moves in a block at most, in dB: 10 dB a second.
/// Swinging between 0 and 14 dB at 48 dB a second cost no PESQ against
/// a lift halfway.
const LIFT_STEP: f32 = 0.1;
/// The blocks of speech the lift goes by, the last 5 s of them, and how
/// many it waits for before it leaves the lift it started from.
const LIFT_OVER: usize = 500;
const LIFT_AFTER: usize = 100;
/// A block quieter than this isn't speech to go by, in RMS dBFS: libDF's
/// own digital silence.
const LIFT_FLOOR: f32 = -70.0;

/// Blocks inside DeepFilterNet: those that have gone in and not come
/// out.
const INSIDE: usize = DEEP_FILTER_NET_LAG / BLOCK;

/// Brings a quiet microphone up to the level DeepFilterNet hears speech
/// best at, on its way into the network, and back down on its way out,
/// so what follows gets the level the microphone had. DeepFilterNet
/// depends on the level itself, not only on how far speech is above the
/// noise: with speech at -40 dBFS it took the first words after 3 s or
/// more of noise for noise, 662 ms late on average over 384 mixes, and
/// 44 ms with all of it 14 dB louder; with speech at -50 dBFS over typing
/// it turned the speech down 30 dB. From -32 to -26 dBFS it does best.
/// Louder it loses a little, 2 dB of the speech over typing from -14
/// dBFS up, so a loud microphone stays as it is.
struct Lift {
    /// The levels of the last blocks taken for speech, in RMS dBFS, and
    /// where the next goes once there are [`LIFT_OVER`].
    levels: Vec<f32>,
    next: usize,
    scratch: Vec<f32>,
    /// The lift the levels ask for, in dB: the one it started from until
    /// there are [`LIFT_AFTER`] of them.
    wanted: f32,
    /// The lift at the end of the last block in, in dB and as a gain.
    decibels: f32,
    gain: f32,
    /// Last lift value written to the process-wide atomic.
    #[cfg(not(test))]
    stored_decibels: f32,
    /// Cached 90th percentile of `levels`, to skip selection when unchanged.
    loud: Option<f32>,
    /// The gain at the start and end of each block inside the network,
    /// oldest first, then of the pair going in.
    inside: [[f32; 2]; INSIDE + PAIR],
}

impl Lift {
    /// Starts from a lift in dB, as the last call's microphone had.
    fn new(decibels: f32) -> Self {
        let decibels = decibels.clamp(0.0, MOST_LIFT);
        let gain = 10f32.powf(decibels / 20.0);
        Self {
            levels: Vec::new(),
            next: 0,
            scratch: Vec::new(),
            wanted: decibels,
            decibels,
            gain,
            #[cfg(not(test))]
            stored_decibels: f32::NAN,
            loud: None,
            inside: [[gain; 2]; INSIDE + PAIR],
        }
    }

    /// Raises a pair in full scale on its way into the network, moving
    /// toward the lift wanted, and returns each block's level before.
    fn raise(&mut self, pair: &mut [f32]) -> [f32; PAIR] {
        let wanted = if super::lifting() { self.wanted } else { 0.0 };
        let mut levels = [f32::NEG_INFINITY; PAIR];
        let entering = &mut self.inside[INSIDE..];
        let blocks = pair.as_chunks_mut::<BLOCK>().0;
        for ((block, level), gains) in blocks.iter_mut().zip(&mut levels).zip(entering) {
            let power = block.iter().map(|sample| sample * sample).sum::<f32>() / BLOCK as f32;
            *level = 10.0 * power.max(1e-12).log10();
            let start = self.gain;
            if self.decibels != wanted {
                self.decibels += (wanted - self.decibels).clamp(-LIFT_STEP, LIFT_STEP);
                self.gain = 10f32.powf(self.decibels / 20.0);
            }
            if start != self.gain {
                let step = (self.gain - start) / BLOCK as f32;
                for (index, sample) in block.iter_mut().enumerate() {
                    *sample *= start + step * index as f32;
                }
            } else if start != 1.0 {
                block.iter_mut().for_each(|sample| *sample *= start);
            }
            *gains = [start, self.gain];
        }
        // Tests run side by side, and each starts from no lift.
        #[cfg(not(test))]
        if self.decibels != self.stored_decibels {
            self.stored_decibels = self.decibels;
            super::set_lift(self.decibels);
        }
        levels
    }

    /// Lowers the pair coming out of the network, [`INSIDE`] blocks
    /// after it went in, by what each of its samples was raised by.
    fn lower(&mut self, pair: &mut [f32]) {
        for (block, [start, end]) in pair.as_chunks_mut::<BLOCK>().0.iter_mut().zip(self.inside) {
            if start == end && start != 1.0 {
                let inv = 1.0 / start;
                block.iter_mut().for_each(|sample| *sample *= inv);
            } else if start != end {
                let step = (end - start) / BLOCK as f32;
                for (index, sample) in block.iter_mut().enumerate() {
                    *sample /= start + step * index as f32;
                }
            }
        }
        self.inside.copy_within(PAIR.., 0);
    }

    /// Takes the level of a block DeepFilterNet took for speech, as it
    /// was before the lift.
    fn speech(&mut self, level: f32) {
        if level < LIFT_FLOOR {
            return;
        }
        let needs_update = if self.levels.len() < LIFT_OVER {
            let prev_len = self.levels.len();
            self.levels.push(level);
            let new_len = self.levels.len();
            if new_len < LIFT_AFTER {
                return;
            }
            match self.loud {
                None => true,
                Some(loud) => {
                    let same_tenth = new_len / 10 == prev_len / 10;
                    !((same_tenth && level < loud) || (!same_tenth && level > loud))
                }
            }
        } else {
            let old = self.levels[self.next];
            self.levels[self.next] = level;
            self.next = (self.next + 1) % LIFT_OVER;
            match self.loud {
                None => true,
                Some(loud) => {
                    !((old < loud && level < loud) || (old > loud && level > loud) || old == level)
                }
            }
        };
        if !needs_update {
            return;
        }
        self.scratch.clear();
        self.scratch.extend_from_slice(&self.levels);
        let tenth = self.scratch.len() - 1 - self.scratch.len() / 10;
        let (_, loud, _) = self.scratch.select_nth_unstable_by(tenth, f32::total_cmp);
        self.loud = Some(*loud);
        let wanted = (LIFT_TO - *loud).min(MOST_LIFT);
        self.wanted = if wanted < LEAST_LIFT { 0.0 } else { wanted };
    }
}

/// Takes out a microphone's noise, a pair of blocks at a time, and tells
/// which blocks are speech.
pub struct Denoiser {
    suppressor: Suppressor,
    network: Network,
    /// The attenuation limit in dB, and the share of the microphone it
    /// mixes back in.
    limit: f32,
    mix: f32,
    /// A pair's samples, in full scale, before and after DeepFilterNet;
    /// RNNoise uses a block of `noisy`.
    noisy: Vec<f32>,
    clean: Vec<f32>,
    /// RNNoise's output is a block behind: the input it lines up with.
    previous: Vec<f32>,
    /// Takes clicks out of DeepFilterNet's output while asked to.
    declicker: Option<crate::declick::Declicker>,
    /// How many blocks in a row DeepFilterNet took for noise alone.
    noise: u32,
    /// Brings a quiet microphone up for DeepFilterNet.
    lift: Lift,
}

/// What becomes of the blocks the denoiser puts out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The voice gate decides from their speech estimate, so in a pause
    /// DeepFilterNet runs only its encoder, unless a block of the pair
    /// isn't noise.
    Gated,
    /// They're sent, pauses too, as while push-to-talk's key is down.
    Always,
    /// They aren't, as while the key is up: DeepFilterNet runs only its
    /// encoder, which keeps its state and its speech estimate going, and
    /// puts out the strength's mix of the microphone.
    Never,
}

/// How far DeepFilterNet's output is behind its input, in samples.
const DEEP_FILTER_NET_LAG: usize = 3 * BLOCK;

enum Network {
    DeepFilterNet(Box<DfTract>),
    RNNoise(Box<nnnoiseless::DenoiseState<'static>>),
    /// RNNoise only hears speech; the block goes out as it came.
    Off(Box<nnnoiseless::DenoiseState<'static>>),
}

impl Denoiser {
    /// DeepFilterNet takes about 60 ms to load. If it doesn't, RNNoise
    /// stands in.
    pub fn new(suppressor: Suppressor, limit: f32) -> Self {
        Self::lifted_by(suppressor, limit, super::lift())
    }

    /// The same, its microphone lifted by `lift` dB to begin with.
    pub(crate) fn lifted_by(suppressor: Suppressor, limit: f32, lift: f32) -> Self {
        let network = match suppressor {
            Suppressor::DeepFilterNet => match deep_filter_net() {
                Ok(network) => Network::DeepFilterNet(Box::new(network)),
                Err(error) => {
                    tracing::warn!(?error, "DeepFilterNet didn't load; RNNoise stands in");
                    Network::RNNoise(nnnoiseless::DenoiseState::new())
                }
            },
            Suppressor::RNNoise => Network::RNNoise(nnnoiseless::DenoiseState::new()),
            Suppressor::Off => Network::Off(nnnoiseless::DenoiseState::new()),
        };
        let mut denoiser = Self {
            suppressor,
            network,
            limit: f32::NAN,
            mix: 0.0,
            noisy: vec![0.0; PAIR * BLOCK],
            clean: vec![0.0; PAIR * BLOCK],
            previous: vec![0.0; BLOCK],
            declicker: None,
            noise: 0,
            lift: Lift::new(lift),
        };
        denoiser.limit(limit);
        denoiser
    }

    /// Limits how far noise is turned down, in dB; [`super::FULL`] or
    /// more takes out all it can. libDF mixes the microphone back into
    /// its spectrum; RNNoise's output gets the same mix of the block it
    /// lines up with.
    pub fn limit(&mut self, decibels: f32) {
        if decibels == self.limit {
            return;
        }
        self.limit = decibels;
        self.mix = if decibels >= super::FULL {
            0.0
        } else {
            10f32.powf(-decibels.max(1.0) / 20.0)
        };
        if let Network::DeepFilterNet(network) = &mut self.network {
            // libDF skips the network below 0.01 dB and calls every
            // block speech.
            network.set_atten_lim(decibels.max(1.0));
        }
    }

    /// The suppressor asked for, whichever stands in.
    pub fn suppressor(&self) -> Suppressor {
        self.suppressor
    }

    /// How far the microphone is lifted for DeepFilterNet now, in dB.
    pub fn lifted(&self) -> f32 {
        self.lift.decibels
    }

    /// Takes the noise out of two 10 ms blocks of mono, in 16-bit range,
    /// in place, and returns whether each is speech. DeepFilterNet's
    /// output is 30 ms behind its input, 31 with the declicker, RNNoise's
    /// 10 ms. `sent` holds for both blocks.
    ///
    /// `lightly`, DeepFilterNet runs only its encoder, a third of its
    /// work, which keeps its state and its speech estimate going, and
    /// the blocks pass as they came, at the same delay: for catching up
    /// when the microphone falls behind. RNNoise is cheap enough to run
    /// in full.
    pub fn pair(
        &mut self,
        pair: &mut [[f32; BLOCK]; PAIR],
        sent: Sent,
        lightly: bool,
    ) -> [bool; PAIR] {
        match &mut self.network {
            Network::DeepFilterNet(network) => {
                if super::declick() {
                    let declicker = self
                        .declicker
                        .get_or_insert_with(|| crate::declick::Declicker::new(DEEP_FILTER_NET_LAG));
                    for block in pair.iter() {
                        declicker.input(block);
                    }
                } else {
                    self.declicker = None;
                }
                for (value, sample) in self.noisy.iter_mut().zip(pair.as_flattened()) {
                    *value = sample / FULL_SCALE;
                }
                let levels = self.lift.raise(&mut self.noisy);
                let noisy = ArrayView2::from_shape((1, PAIR * BLOCK), &self.noisy).unwrap();
                let clean = ArrayViewMut2::from_shape((1, PAIR * BLOCK), &mut self.clean).unwrap();
                // libDF skips its decoders below its lowest threshold,
                // putting out the limit's mix of the block, and above
                // its highest, passing the block as it is; they run for
                // both blocks when either needs them.
                network.min_db_thresh = match sent {
                    Sent::Never => f32::INFINITY,
                    Sent::Gated if self.noise >= PAUSE => NOISE_ONLY,
                    Sent::Gated | Sent::Always => f32::NEG_INFINITY,
                };
                network.max_db_erb_thresh = if lightly {
                    f32::NEG_INFINITY
                } else {
                    GAINS_UP_TO
                };
                let mut snr = [0.0; PAIR];
                if let Err(error) = network.process_frames(noisy, clean, &mut snr) {
                    tracing::warn!(%error, "DeepFilterNet failed on a pair of blocks");
                    self.clean.copy_from_slice(&self.noisy);
                    snr = [f32::MIN; PAIR];
                }
                self.lift.lower(&mut self.clean);
                for (level, snr) in levels.into_iter().zip(snr) {
                    if snr >= SPEECH_SNR {
                        self.lift.speech(level);
                    }
                }
                for (sample, value) in pair.as_flattened_mut().iter_mut().zip(&self.clean) {
                    *sample = value * FULL_SCALE;
                }
                if let Some(declicker) = &mut self.declicker {
                    for block in pair.iter_mut() {
                        declicker.output(block);
                    }
                }
                snr.map(|snr| {
                    self.noise = if snr < NOISE_ONLY {
                        self.noise.saturating_add(1)
                    } else {
                        0
                    };
                    snr >= SPEECH_SNR
                })
            }
            Network::RNNoise(network) => pair.each_mut().map(|block| {
                let noisy = &mut self.noisy[..BLOCK];
                noisy.copy_from_slice(block);
                let probability = network.process_frame(block, noisy);
                if self.mix > 0.0 {
                    for (sample, noisy) in block.iter_mut().zip(&self.previous) {
                        *sample += (noisy - *sample) * self.mix;
                    }
                }
                self.previous.copy_from_slice(noisy);
                probability >= SPEECH_PROBABILITY
            }),
            Network::Off(network) => pair.each_ref().map(|block| {
                network.process_frame(&mut self.clean[..BLOCK], block) >= SPEECH_PROBABILITY
            }),
        }
    }
}

/// DeepFilterNet 3 with both its stages on every block outside a pause
/// ([`PAUSE`]), as libDF's own command line runs them on every block. The
/// library's defaults skip deep filtering above
/// 20 dB SNR and gains above 30, which dulled clean speech (PESQ 3.91
/// rather than 4.53) and took up to 5 dB off speech over a fan.
fn deep_filter_net() -> anyhow::Result<DfTract> {
    let settings = RuntimeParams::default()
        .with_thresholds(-15.0, GAINS_UP_TO, GAINS_UP_TO)
        .with_frames(PAIR);
    DfTract::new(DfParams::default(), &settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sine at `level` RMS dBFS, in full scale, `blocks` long.
    fn tone(level: f32, blocks: usize) -> Vec<f32> {
        let peak = 10f32.powf(level / 20.0) * std::f32::consts::SQRT_2;
        (0..blocks * BLOCK)
            .map(|index| peak * (index as f32 * 0.05).sin())
            .collect()
    }

    /// Puts `input` through the lift as the network's delay would: in
    /// raised, out three blocks later lowered.
    fn through(lift: &mut Lift, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut inside = std::collections::VecDeque::from(vec![0.0; DEEP_FILTER_NET_LAG]);
        let (mut raised, mut output) = (Vec::new(), Vec::new());
        for pair in input.as_chunks::<{ PAIR * BLOCK }>().0 {
            let mut pair = pair.to_vec();
            lift.raise(&mut pair);
            raised.extend_from_slice(&pair);
            inside.extend(pair);
            let mut out: Vec<f32> = inside.drain(..PAIR * BLOCK).collect();
            lift.lower(&mut out);
            output.extend(out);
        }
        (raised, output)
    }

    #[test]
    fn a_quiet_microphone_is_lifted_by_its_loudest_tenth_of_speech() {
        let mut lift = Lift::new(0.0);
        // Under a second of speech says nothing yet.
        for _ in 0..LIFT_AFTER - 1 {
            lift.speech(-34.0);
        }
        assert_eq!(lift.wanted, 0.0);
        lift.speech(-34.0);
        assert_eq!(lift.wanted, 14.0);
        // The quiet ends of words don't count, nor does near silence.
        for _ in 0..LIFT_OVER * 4 / 5 {
            lift.speech(-55.0);
            lift.speech(-90.0);
        }
        assert_eq!(lift.wanted, 14.0);
        // Louder speech brings it down once it's over a tenth of the
        // last 5 s.
        for _ in 0..LIFT_OVER / 10 {
            lift.speech(-26.0);
        }
        assert_eq!(lift.wanted, 14.0);
        lift.speech(-26.0);
        assert_eq!(lift.wanted, 6.0);
        // A microphone too quiet to tell gets the most.
        let mut lift = Lift::new(0.0);
        for _ in 0..LIFT_AFTER {
            lift.speech(-60.0);
        }
        assert_eq!(lift.wanted, MOST_LIFT);
    }

    #[test]
    fn a_microphone_loud_enough_stays_as_it_is_to_the_bit() {
        let mut lift = Lift::new(0.0);
        for _ in 0..LIFT_OVER {
            lift.speech(LIFT_TO - LEAST_LIFT + 0.5);
        }
        assert_eq!(lift.wanted, 0.0);
        let input = tone(-22.0, 20);
        let (raised, output) = through(&mut lift, &input);
        assert_eq!(raised, input);
        assert_eq!(output[DEEP_FILTER_NET_LAG..], input[..17 * BLOCK]);
    }

    #[test]
    fn what_goes_in_lifted_comes_out_at_its_level() {
        let mut lift = Lift::new(0.0);
        for _ in 0..LIFT_AFTER {
            lift.speech(-34.0);
        }
        let input = tone(-40.0, 200);
        let (raised, output) = through(&mut lift, &input);
        assert!((lift.decibels - 14.0).abs() < 1e-3, "{} dB", lift.decibels);
        let level = |samples: &[f32]| {
            10.0 * (samples.iter().map(|sample| sample * sample).sum::<f32>()
                / samples.len() as f32)
                .log10()
        };
        // A second in, it's 10 dB up; from 1.4 s, 14.
        let second = level(&raised[99 * BLOCK..101 * BLOCK]);
        assert!((second + 30.0).abs() < 0.2, "{second} dBFS a second in");
        let end = level(&raised[150 * BLOCK..]);
        assert!((end + 26.0).abs() < 0.1, "{end} dBFS at the end");
        for (at, (out, came)) in output[DEEP_FILTER_NET_LAG..].iter().zip(&input).enumerate() {
            assert!(
                (out - came).abs() <= came.abs() * 1e-5,
                "sample {at}: {out} for {came}"
            );
        }
    }

    /// A lift on its way down goes through DeepFilterNet itself and
    /// comes out at the level the microphone had: run lightly, which
    /// passes the microphone through the network's frames as it came,
    /// the output is the input, as late as ever. A block out of step
    /// would leave it 0.1 dB off, 38 dB under the signal.
    #[test]
    fn a_moving_lift_comes_out_of_deep_filter_net_at_its_level() {
        let mut denoiser = Denoiser::lifted_by(Suppressor::DeepFilterNet, 30.0, 14.0);
        assert_eq!(denoiser.lifted(), 14.0);
        denoiser.lift.wanted = 0.0;
        let mut seed = 5u32;
        // About -40 dBFS.
        let input: Vec<f32> = (0..160 * BLOCK)
            .map(|index| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = (seed >> 16) as f32 / 65536.0 * 100.0 - 50.0;
                noise + 450.0 * (index as f32 * 0.037).sin()
            })
            .collect();
        let mut output = Vec::with_capacity(input.len());
        for noisy in input.as_chunks::<{ PAIR * BLOCK }>().0 {
            let mut pair = [[0.0; BLOCK]; PAIR];
            pair.as_flattened_mut().copy_from_slice(noisy);
            denoiser.pair(&mut pair, Sent::Always, true);
            output.extend_from_slice(pair.as_flattened());
        }
        assert_eq!(denoiser.lifted(), 0.0);
        let lag = DEEP_FILTER_NET_LAG
            + if crate::noise::declick() {
                crate::declick::DELAY
            } else {
                0
            };
        // While it moved, the first 1.4 s.
        let (mut signal, mut error) = (0.0, 0.0);
        for at in 10 * BLOCK..140 * BLOCK {
            let came = input[at - lag];
            signal += came * came;
            error += (output[at] - came).powi(2);
        }
        let below = 10.0 * (signal / error).log10();
        assert!(below > 50.0, "passed {below} dB above the error");
    }

    #[test]
    fn a_call_starts_from_the_lift_the_last_had() {
        let mut lift = Lift::new(14.0);
        let input = tone(-40.0, 4);
        let (raised, _) = through(&mut lift, &input);
        for (raised, came) in raised.iter().zip(&input) {
            assert!((raised / came - 5.011_872).abs() < 1e-4 || *came == 0.0);
        }
        // Past the most, it's the most.
        assert_eq!(Lift::new(60.0).decibels, MOST_LIFT);
        assert_eq!(Lift::new(-3.0).decibels, 0.0);
    }
}
