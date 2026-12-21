//! A/B against libwebrtc's audio processing, through LiveKit's module as
//! Discord voice used it before sonora (a dev-dependency now). A spoken
//! sentence plays on the speakers and comes back into the microphone through
//! a made-up room; halfway, someone near the microphone speaks over it. Each
//! canceller is measured on how much echo it takes out while only the far
//! end speaks (ERLE), and on how much of the near voice survives when both
//! do. Run with `--nocapture` to see the numbers.

use livekit::webrtc::native::apm::AudioProcessingModule;

use super::{Apm, BLOCK};
use crate::discord_audio::ECHO_DELAY_MS;

fn speech(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| f32::from(i16::from_le_bytes(*pair)))
        .collect()
}

fn far() -> Vec<f32> {
    speech(include_bytes!(
        "../../../../../testing/fixtures/speech/speech-far.s16"
    ))
}

fn near() -> Vec<f32> {
    speech(include_bytes!(
        "../../../../../testing/fixtures/speech/speech-near.s16"
    ))
}

/// The room: the speakers' sound 10 ms later at half its level, then a few
/// fainter reflections over the next 40 ms.
const ROOM: [(usize, f32); 7] = [
    (480, 0.5),
    (700, -0.22),
    (1050, 0.15),
    (1400, -0.1),
    (1800, 0.08),
    (2300, -0.05),
    (2900, 0.03),
];

/// What the speakers play (the far sentence twice) and what the microphone
/// hears: their echo through [`ROOM`], with the near sentence over the
/// second half, and the near sentence alone, aligned with the microphone.
fn scene() -> (Vec<i16>, Vec<i16>, Vec<f32>) {
    let far = far();
    let played: Vec<f32> = far.iter().chain(&far).copied().collect();
    let length = played.len();
    let mut near_alone = vec![0.0f32; length];
    for (at, sample) in near().iter().enumerate() {
        if let Some(slot) = near_alone.get_mut(far.len() + at) {
            *slot = *sample;
        }
    }
    let mut seed = 0x2545_f491u32;
    let microphone: Vec<i16> = (0..length)
        .map(|at| {
            let echo: f32 = ROOM
                .iter()
                .filter_map(|&(delay, gain)| at.checked_sub(delay).map(|from| played[from] * gain))
                .sum();
            // A faint noise floor, about -70 dBFS, as a quiet room has.
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let noise = (seed as f32 / u32::MAX as f32 - 0.5) * 20.0;
            (echo + near_alone[at] + noise).clamp(-32768.0, 32767.0) as i16
        })
        .collect();
    let played = played
        .iter()
        .flat_map(|sample| [*sample as i16, *sample as i16])
        .collect();
    (played, microphone, near_alone)
}

fn energy(samples: impl Iterator<Item = f32>) -> f64 {
    samples
        .map(|sample| f64::from(sample) * f64::from(sample))
        .sum()
}

/// The most the processing may delay the microphone by, in samples.
const LAGS: usize = 480;

struct Scores {
    /// Echo taken out while only the far end speaks, in dB.
    erle: f64,
    /// How well the output matches the near voice alone while both speak:
    /// its energy over that of what differs, in dB.
    near: f64,
}

/// Runs the scene through a canceller, 10 ms at a time: what the speakers
/// played first, then the microphone's block, as the microphone's thread
/// does.
fn score(mut process: impl FnMut(&[i16], &mut [i16])) -> Scores {
    let (played, microphone, near_alone) = scene();
    let mut out = Vec::with_capacity(microphone.len());
    for (block, played) in microphone
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(played.as_chunks::<{ BLOCK * 2 }>().0)
    {
        let mut block = block.to_vec();
        process(&played[..], &mut block);
        out.extend(block);
    }
    let second = |seconds: f32| (seconds * 48_000.0) as usize;
    // The far end alone, after a second to settle.
    let single = second(1.0)..second(2.5);
    let erle = 10.0
        * (energy(microphone[single.clone()].iter().map(|s| f32::from(*s)))
            / energy(out[single].iter().map(|s| f32::from(*s))))
        .log10();
    // Both, past the near voice's first half second, at the lag the
    // processing's filter banks delay the voice by.
    let double = second(3.0)..second(4.9);
    let near = (0..LAGS)
        .map(|lag| {
            10.0 * (energy(near_alone[double.clone()].iter().copied())
                / energy(
                    out[double.start + lag..double.end + lag]
                        .iter()
                        .zip(&near_alone[double.clone()])
                        .map(|(out, near)| f32::from(*out) - near),
                ))
            .log10()
        })
        .fold(f64::NEG_INFINITY, f64::max);
    Scores { erle, near }
}

#[test]
fn sonora_cancels_echo_as_libwebrtc_did() {
    let mut webrtc = AudioProcessingModule::new(true, false, true, false);
    let _ = webrtc.set_stream_delay_ms(ECHO_DELAY_MS);
    let theirs = score(|played, block| {
        let _ = webrtc.process_reverse_stream(&mut played.to_vec(), 48_000, 2);
        let _ = webrtc.process_stream(block, 48_000, 1);
    });
    let mut sonora = Apm::echo();
    sonora.set_stream_delay_ms(ECHO_DELAY_MS);
    let ours = score(|played, block| {
        sonora.render(played);
        sonora.capture(block);
    });
    println!(
        "echo: ERLE sonora {:.1} dB, libwebrtc {:.1} dB; near voice in double talk \
         sonora {:.1} dB, libwebrtc {:.1} dB",
        ours.erle, theirs.erle, ours.near, theirs.near
    );
    assert!(
        ours.erle > 15.0,
        "sonora takes the echo out: {:.1} dB",
        ours.erle
    );
    assert!(
        ours.erle > theirs.erle - 6.0,
        "{:.1} dB beside {:.1}",
        ours.erle,
        theirs.erle
    );
    assert!(
        ours.near > theirs.near - 3.0,
        "the near voice survives: {:.1} dB beside {:.1}",
        ours.near,
        theirs.near
    );
}

#[test]
fn sonora_raises_a_quiet_voice_as_libwebrtc_did() {
    // The near sentence at -30 dB, three times over: after the first, both
    // gain controls have found their gain.
    let quiet: Vec<i16> = near()
        .iter()
        .chain(&near())
        .chain(&near())
        .map(|sample| (sample * 0.0316) as i16)
        .collect();
    let level = |process: &mut dyn FnMut(&mut [i16])| {
        let mut out = Vec::new();
        for block in quiet.as_chunks::<BLOCK>().0 {
            let mut block = block.to_vec();
            process(&mut block);
            out.extend(block);
        }
        let tail = &out[out.len() / 3..];
        10.0 * (energy(tail.iter().map(|s| f32::from(*s)))
            / tail.len() as f64
            / (32768.0 * 32768.0))
            .log10()
    };
    let input = level(&mut |_| {});
    let mut webrtc = AudioProcessingModule::new(false, true, false, false);
    let theirs = level(&mut |block| {
        let _ = webrtc.process_stream(block, 48_000, 1);
    });
    let mut sonora = Apm::gain();
    let ours = level(&mut |block| sonora.capture(block));
    println!("gain: in {input:.1} dBFS; out sonora {ours:.1} dBFS, libwebrtc {theirs:.1} dBFS");
    assert!(
        ours > input + 6.0,
        "sonora raises it: {ours:.1} from {input:.1}"
    );
    assert!(
        (ours - theirs).abs() < 3.0,
        "{ours:.1} dBFS beside {theirs:.1}"
    );
}
