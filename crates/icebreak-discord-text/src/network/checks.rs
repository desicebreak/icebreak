//! What Discord readies in Icebreak's folder before a session starts, and
//! the check that its native libraries link and work.

use std::path::Path;

/// Keeps the cookies Discord sets, and the account as last seen, in `root`
/// across restarts, and the pickers' pictures while Icebreak runs.
pub(super) fn keep_files(root: &Path) {
    icebreak_discord_api::cache::keep_in(root.to_path_buf());
    icebreak_discord_api::cookies::keep_in_cache();
    #[cfg(unix)]
    icebreak_media::decoders::shelve_in(root);
}

/// Makes a microphone source and runs Opus, with no device or session.
pub(super) fn check_build() {
    let _ = icebreak_discord_voice_net::voice::live_microphone();
    check_opus();
}

/// Encodes a tone and decodes it again to check the shared ropus codec
/// works on each platform.
fn check_opus() {
    use icebreak_discord_voice_net::opus::{Application, Decoder, Encoder};
    const RATE: u32 = 48_000;
    const FRAME: usize = RATE as usize / 50;
    let tone: Vec<f32> = (0..FRAME)
        .flat_map(|at| {
            let sample = 0.5 * (at as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin();
            [sample, sample]
        })
        .collect();
    let mut encoder = Encoder::new(2, Application::Audio, 128_000).expect("an Opus encoder");
    let mut decoder = Decoder::new(2).expect("an Opus decoder");
    let mut packet = [0u8; 4000];
    let mut decoded = vec![0i16; FRAME * 2];
    // The first frames are mostly the encoder's lookahead.
    for _ in 0..5 {
        let size = encoder
            .encode_float(&tone, &mut packet)
            .expect("Opus encodes");
        let frames = decoder
            .decode(&packet[..size], &mut decoded, false)
            .expect("Opus decodes");
        assert_eq!(frames, FRAME, "Opus decoded the wrong length");
    }
    let peak = decoded.iter().fold(0f32, |peak, &sample| {
        peak.max(f32::from(sample).abs() / 32_768.0)
    });
    assert!(peak > 0.3, "Opus lost the tone: its peak is {peak}");
}
