//! Tests of the denoisers' effect on noise and speech.

use std::fmt::Write as _;
use std::time::Instant;

use super::*;

/// What's left of 2 s of steady noise after a denoiser, in dB below it.
fn turned_down(suppressor: Suppressor, strength: Strength) -> f32 {
    let mut denoiser = Denoiser::new(suppressor, strength.limit());
    let (mut seed, mut before, mut after) = (1u32, 0.0, 0.0);
    for index in 0..100 {
        let mut pair = [[0.0; BLOCK]; PAIR];
        for sample in pair.as_flattened_mut() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *sample = (seed >> 16) as f32 / 65536.0 * 2000.0 - 1000.0;
        }
        let energy = |pair: &[[f32; BLOCK]; PAIR]| {
            pair.as_flattened()
                .iter()
                .map(|sample| sample * sample)
                .sum::<f32>()
        };
        // The networks take a while to learn the noise.
        if index >= 50 {
            before += energy(&pair);
        }
        denoiser.pair(&mut pair, Sent::Gated, false);
        if index >= 50 {
            after += energy(&pair);
        }
    }
    10.0 * (before / after).log10()
}

#[test]
fn a_lighter_strength_leaves_more_noise_and_off_leaves_it_all() {
    for suppressor in [Suppressor::DeepFilterNet, Suppressor::RNNoise] {
        let [full, medium, light] =
            [Strength::Full, Strength::Medium, Strength::Light].map(|strength| {
                let down = turned_down(suppressor, strength);
                // DeepFilterNet takes white noise down to its limit;
                // RNNoise hardly hears it as noise.
                if suppressor == Suppressor::DeepFilterNet && strength != Strength::Full {
                    assert!(
                        (down - strength.limit()).abs() < 1.0,
                        "{strength:?}: {down} dB"
                    );
                }
                down
            });
        assert!(
            full > medium && medium > light && light > 0.0,
            "{suppressor:?}"
        );
    }
    assert_eq!(turned_down(Suppressor::Off, Strength::Full), 0.0);
}

/// Run lightly, as when the microphone falls behind, DeepFilterNet
/// passes the microphone through as it came, as late as its own output,
/// so switching between the two doesn't jump.
#[test]
fn deep_filter_net_run_lightly_passes_the_block_at_its_delay() {
    let mut denoiser = Denoiser::new(Suppressor::DeepFilterNet, Strength::Medium.limit());
    let mut seed = 7u32;
    let input: Vec<f32> = (0..160 * BLOCK)
        .map(|index| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 16) as f32 / 65536.0 * 600.0 - 300.0;
            noise + 3000.0 * (index as f32 * 0.037).sin()
        })
        .collect();
    let mut output = Vec::with_capacity(input.len());
    for (index, noisy) in input.as_chunks::<{ PAIR * BLOCK }>().0.iter().enumerate() {
        let mut pair = [[0.0; BLOCK]; PAIR];
        pair.as_flattened_mut().copy_from_slice(noisy);
        // Sent whatever it is, as push-to-talk's held key sends it: a
        // steady tone would otherwise make a pause.
        denoiser.pair(&mut pair, Sent::Always, index >= 50);
        output.extend_from_slice(pair.as_flattened());
    }
    let lag = 3 * BLOCK + if declick() { crate::declick::DELAY } else { 0 };
    // A block for the frames that overlap the switch.
    let (mut signal, mut error) = (0.0, 0.0);
    for at in 102 * BLOCK..output.len() {
        let came = input[at - lag];
        signal += came * came;
        error += (output[at] - came).powi(2);
    }
    let below = 10.0 * (signal / error).log10();
    assert!(below > 40.0, "passed {below} dB above the error");
}

/// libDF's networks run once for a pair of blocks, and each block comes
/// out as it does from networks run once for each.
#[test]
fn deep_filter_net_takes_a_pair_as_it_takes_one_block_at_a_time() {
    let mut seed = 3u32;
    let input: Vec<f32> = (0..200 * BLOCK)
        .map(|index| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 16) as f32 / 65536.0 * 0.02 - 0.01;
            // A voice-like tone, on for half a second at a time.
            let on = (index / 24_000) % 2 == 0;
            noise
                + if on {
                    0.2 * (index as f32 * 0.021).sin()
                } else {
                    0.0
                }
        })
        .collect();
    let run = |frames: usize| {
        let settings = df::tract::RuntimeParams::default()
            .with_thresholds(-15.0, 35.0, 35.0)
            .with_atten_lim(30.0)
            .with_frames(frames);
        let mut network =
            df::tract::DfTract::new(df::tract::DfParams::default(), &settings).unwrap();
        network.min_db_thresh = f32::NEG_INFINITY;
        let (mut output, mut clean) = (Vec::new(), vec![0.0; frames * BLOCK]);
        let mut snr = vec![0.0; frames];
        for noisy in input.chunks_exact(frames * BLOCK) {
            network
                .process_frames(
                    ndarray::ArrayView2::from_shape((1, frames * BLOCK), noisy).unwrap(),
                    ndarray::ArrayViewMut2::from_shape((1, frames * BLOCK), &mut clean).unwrap(),
                    &mut snr,
                )
                .unwrap();
            output.extend_from_slice(&clean);
        }
        output
    };
    let (one, pairs) = (run(1), run(PAIR));
    let signal: f32 = one.iter().map(|sample| sample * sample).sum();
    let error: f32 = one.iter().zip(&pairs).map(|(a, b)| (a - b).powi(2)).sum();
    let below = 10.0 * (signal / error).log10();
    assert!(below > 100.0, "pairs differ {below} dB below the signal");
}

/// Runs a recording through both suppressors alone, without the rest of
/// the microphone's processing: raw mono f32 48 kHz in full scale from
/// `ICEBREAK_NOISE_IN`, written to `ICEBREAK_NOISE_OUT` + `deepfilternet.f32` and
/// `rnnoise.f32`, with a CSV beside each of every block's microseconds
/// (half its pair's),
/// DeepFilterNet's SNR estimate and RNNoise's speech probability, each
/// on the recording as it is, whether the suppressor took the block for
/// speech, and the lift it had, in dB. It
/// prints how long DeepFilterNet took to load and the memory it took.
/// `ICEBREAK_NOISE_LIMIT` limits the attenuation, in dB.
/// `ICEBREAK_NOISE_LIFT=off` leaves a quiet microphone as it is for
/// DeepFilterNet; a number is the lift in dB it starts from.
/// `ICEBREAK_NOISE_ONLY=deepfilternet` runs it alone, without the two
/// estimates.
#[test]
#[ignore = "needs ICEBREAK_NOISE_IN and ICEBREAK_NOISE_OUT"]
fn compares_suppressors() {
    let input: Vec<f32> = std::fs::read(std::env::var("ICEBREAK_NOISE_IN").unwrap())
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes) * 32768.0)
        .collect();
    let out = std::env::var("ICEBREAK_NOISE_OUT").unwrap();
    let resident = || {
        let status = std::fs::read_to_string("/proc/self/status").unwrap();
        let line = status
            .lines()
            .find(|line| line.starts_with("VmRSS:"))
            .unwrap();
        line.split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<f64>()
            .unwrap()
            / 1024.0
    };
    let (before, started) = (resident(), Instant::now());
    let limit = std::env::var("ICEBREAK_NOISE_LIMIT").map_or(FULL, |limit| limit.parse().unwrap());
    if std::env::var("ICEBREAK_DECLICK").is_ok_and(|value| value == "off") {
        set_declick(false);
    }
    let lift = match std::env::var("ICEBREAK_NOISE_LIFT").as_deref() {
        Ok("off") => {
            set_lifting(false);
            0.0
        }
        Ok(lift) => lift.parse().unwrap(),
        Err(_) => 0.0,
    };
    let mut denoisers = vec![Denoiser::lifted_by(Suppressor::DeepFilterNet, limit, lift)];
    println!(
        "DeepFilterNet loaded in {:?}, taking {:.1} MiB",
        started.elapsed(),
        resident() - before
    );
    let alone = std::env::var("ICEBREAK_NOISE_ONLY").is_ok_and(|only| only == "deepfilternet");
    if !alone {
        denoisers.push(Denoiser::new(Suppressor::RNNoise, limit));
    }
    let mut snr = df::tract::DfTract::new(
        df::tract::DfParams::default(),
        &df::tract::RuntimeParams::default(),
    )
    .unwrap();
    let mut vad = nnnoiseless::DenoiseState::new();
    let mut scratch = vec![0.0; BLOCK];
    for mut denoiser in denoisers {
        let suppressor = denoiser.suppressor();
        let (mut samples, mut rows) = (Vec::new(), String::from("us,snr,vad,speech,lift\n"));
        let mut times = Vec::new();
        for noisy in input.as_chunks::<{ PAIR * BLOCK }>().0 {
            let mut pair = [[0.0; BLOCK]; PAIR];
            pair.as_flattened_mut().copy_from_slice(noisy);
            let started = Instant::now();
            let speech = denoiser.pair(&mut pair, Sent::Gated, false);
            // Each block of the pair takes half its time.
            let took = started.elapsed().as_secs_f64() * 1e6 / PAIR as f64;
            let lifted = denoiser.lifted();
            for ((noisy, block), speech) in
                noisy.as_chunks::<BLOCK>().0.iter().zip(&pair).zip(speech)
            {
                times.push(took);
                let (mut estimate, mut probability) = (f32::NAN, f32::NAN);
                if !alone {
                    let scaled: Vec<f32> = noisy.iter().map(|sample| sample / 32768.0).collect();
                    estimate = snr
                        .process(
                            ndarray::ArrayView2::from_shape((1, BLOCK), &scaled).unwrap(),
                            ndarray::ArrayViewMut2::from_shape((1, BLOCK), &mut scratch).unwrap(),
                        )
                        .unwrap();
                    probability = vad.process_frame(&mut scratch, noisy);
                }
                let _ = writeln!(
                    rows,
                    "{took:.1},{estimate:.2},{probability:.3},{},{lifted:.2}",
                    u8::from(speech)
                );
                samples.extend(
                    block
                        .iter()
                        .flat_map(|sample| (sample / 32768.0).to_le_bytes()),
                );
            }
        }
        let name = format!("{suppressor:?}").to_lowercase();
        std::fs::write(format!("{out}{name}.f32"), samples).unwrap();
        std::fs::write(format!("{out}{name}.csv"), rows).unwrap();
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        println!(
            "{name}: {} blocks, mean {mean:.0} us, median {:.0} us, p99 {:.0} us, max {:.0} us",
            times.len(),
            times[times.len() / 2],
            times[times.len() * 99 / 100],
            times[times.len() - 1],
        );
    }
}
