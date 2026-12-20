use super::*;

/// Opus's own special bitrates: `OPUS_AUTO`, and the highest rate the
/// encoder can spend.
const OPUS_AUTO: i32 = -1000;
const OPUS_BITRATE_MAX: i32 = -1;

/// A quiet 20 ms stereo frame, for checks that only need a real packet.
fn tone() -> Vec<f32> {
    (0..960)
        .flat_map(|at| {
            let sample = (at as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5;
            [sample, sample]
        })
        .collect()
}

#[test]
fn every_application_takes_every_legal_kind_of_bitrate() {
    // Only the codec decides which bitrates its rate control takes, from
    // the encoder's own configuration, so the wrapper must not vet them:
    // its sentinels and the rates it accepts are legal here.
    for (application, name) in [(Application::Voice, "voice"), (Application::Audio, "audio")] {
        for bitrate in [OPUS_AUTO, OPUS_BITRATE_MAX, 500, 32_000, 64_000, 128_000] {
            if let Err(error) = Encoder::new(2, application, bitrate) {
                panic!("{name} at {bitrate} bit/s: {error}");
            }
        }
    }
}

#[test]
fn every_application_still_encodes_after_configuring() {
    // Voice sets FEC and a loss estimate; Audio sets neither. Both must
    // come out of `new` working, with those controls accepted.
    let mut packet = [0u8; 1500];
    for (application, name) in [(Application::Voice, "voice"), (Application::Audio, "audio")] {
        let mut encoder = Encoder::new(2, application, 64_000)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let length = encoder
            .encode_float(&tone(), &mut packet)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(length > 3, "{name}: a real packet, not {length} bytes");
    }
}

#[test]
fn a_bitrate_opus_refuses_names_the_setting() {
    // The bitrate control runs after the encoder exists, so this also
    // covers the post-creation failure path: the `?` returns, and the
    // `Encoder` built above it is dropped on the way out.
    let error = match Encoder::new(2, Application::Audio, -1_500) {
        Ok(_) => panic!("Opus took a bitrate it has no such value for"),
        Err(error) => error,
    };
    let message = error.to_string();
    assert!(message.contains("bitrate"), "{message}");
    assert!(message.contains("Opus"), "{message}");
}

#[test]
fn a_refused_control_names_itself_and_spares_the_encoder() {
    // Opus takes a loss estimate of 0 to 100. A refusal is reported with
    // the setting that failed, and the encoder is still usable.
    let mut encoder = Encoder::new(1, Application::Audio, 64_000).unwrap();
    let error = check(encoder.raw.set_packet_loss_perc(101), "the packet loss")
        .expect_err("Opus refuses a loss estimate over 100");
    assert!(error.to_string().contains("packet loss"), "{error}");
    let mut packet = [0u8; 1500];
    let mono: Vec<f32> = tone()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| pair[0])
        .collect();
    assert!(encoder.encode_float(&mono, &mut packet).unwrap() > 3);
}

#[test]
fn the_bitrate_changes_while_encoding() {
    // A call takes a new bitrate between frames: higher spends more
    // bytes on the same sound, and constant spends it on every frame.
    let mut encoder = Encoder::new(2, Application::Audio, 32_000).unwrap();
    let mut packet = [0u8; 1500];
    let mut length = |encoder: &mut Encoder| {
        (0..5)
            .map(|_| encoder.encode_float(&tone(), &mut packet).unwrap())
            .last()
            .unwrap()
    };
    let low = length(&mut encoder);
    encoder.set_bitrate(384_000).unwrap();
    encoder.set_constant_bitrate(true).unwrap();
    let high = length(&mut encoder);
    assert!(high > low * 4, "{low} bytes at 32 kbit/s, {high} at 384");
    // 384 kbit/s over 20 ms, the most a call sends: 960 bytes.
    assert!((900..=960).contains(&high), "{high}");
    encoder.set_constant_bitrate(false).unwrap();
}

#[test]
fn a_stereo_microphone_keeps_its_channels_apart() {
    // A tone in the left channel only, as a stereo microphone sends
    // it, comes out of a call's stereo decoder on the left, and the
    // right stays near silent.
    let mut encoder = Encoder::new(2, Application::Audio, 128_000).unwrap();
    let mut decoder = Decoder::new(2).unwrap();
    let mut packet = [0u8; 1500];
    let mut pcm = [0i16; 960 * 2];
    let (mut left, mut right) = (0u32, 0u32);
    for frame in 0..10 {
        let stereo: Vec<f32> = (0..960)
            .flat_map(|at| {
                let at = (frame * 960 + at) as f32;
                [
                    (at * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5,
                    0.0,
                ]
            })
            .collect();
        let length = encoder.encode_float(&stereo, &mut packet).unwrap();
        decoder.decode(&packet[..length], &mut pcm, false).unwrap();
        if frame >= 2 {
            for pair in pcm.as_chunks::<2>().0 {
                left = left.max(u32::from(pair[0].unsigned_abs()));
                right = right.max(u32::from(pair[1].unsigned_abs()));
            }
        }
    }
    assert!(left > 8_000, "the left channel came through: {left}");
    assert!(
        right * 20 < left,
        "the right stayed quiet: {right} beside {left}"
    );
}

#[test]
fn a_tone_survives_encoding_and_loss() {
    let mut encoder = Encoder::new(1, Application::Voice, 64_000).unwrap();
    let mut decoder = Decoder::new(2).unwrap();
    let mut packet = [0u8; 1500];
    let mut pcm = [0i16; 960 * 2];
    let mut loudest = 0;
    for frame in 0..10 {
        let tone: Vec<f32> = (0..960)
            .map(|at| {
                ((frame * 960 + at) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin()
                    * 0.5
            })
            .collect();
        let length = encoder.encode_float(&tone, &mut packet).unwrap();
        assert!(length > 3, "a real packet");
        assert_eq!(
            decoder.decode(&packet[..length], &mut pcm, false).unwrap(),
            960
        );
        loudest = loudest.max(
            pcm.iter()
                .map(|sample| sample.unsigned_abs())
                .max()
                .unwrap(),
        );
    }
    assert!(loudest > 8_000, "the tone came through: {loudest}");
    assert_eq!(
        decoder.conceal(&mut pcm).unwrap(),
        960,
        "a lost frame fills in"
    );
}
