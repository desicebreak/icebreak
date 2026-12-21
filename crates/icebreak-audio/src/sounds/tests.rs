//! Tests of the rendered sounds.

use super::*;

#[test]
fn sounds_are_short_quiet_and_fade_out() {
    for set in SoundSet::ALL {
        for sound in Sound::ALL {
            let samples = render(set, sound);
            let seconds = samples.len() as f32 / 2.0 / RATE as f32;
            assert!(
                (0.2..1.5).contains(&seconds),
                "{set:?} {sound:?} lasts {seconds} s"
            );
            let peak = samples
                .iter()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            let (_, _, loudness) = score(sound);
            let expected = PEAK * 10f32.powf(loudness / 20.0);
            assert!(
                (peak - expected).abs() < 1e-3,
                "{set:?} {sound:?} peaks at {peak}"
            );
            assert!(
                samples[samples.len() - 2..].iter().all(|s| s.abs() < 1e-4),
                "{set:?} {sound:?} ends silent"
            );
            assert!(
                samples[..2].iter().all(|s| s.abs() < 1e-3),
                "{set:?} {sound:?} starts without a click"
            );
        }
    }
}

#[test]
fn volume_follows_the_square_of_the_slider() {
    assert_eq!(gain(0), 0.0);
    assert_eq!(gain(100), 1.0);
    assert!((gain(50) - 0.25).abs() < 1e-6);
    assert_eq!(gain(200), 4.0);
    assert_eq!(gain(255), 4.0);
    // Twice as loud as their peak is full scale, and no further.
    let loudest = render(SoundSet::Felt, Sound::Join);
    let peak = loudest.iter().fold(0.0f32, |peak, s| peak.max(s.abs()));
    assert!(peak * gain(200) <= 1.0 + 1e-3);
}
