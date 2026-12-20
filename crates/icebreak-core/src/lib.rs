//! Icebreak's application state and native network services, independent of the UI.
//! Matrix and Discord are the `matrix` and `discord` Cargo features.
// Matrix sync's encrypted-event futures exceed rustc's default trait depth.
#![recursion_limit = "256"]
// A build without networks only runs the preview and device checks.
#![cfg_attr(not(any(feature = "matrix", feature = "discord")), allow(dead_code))]

pub mod application;
pub mod backend;
pub mod chat;
pub mod cli;
mod data_directory;
pub use application::{install, new_application};
pub use data_directory::{default_directory, pictures_directory, set_default_directory};
pub mod layout_file;
pub mod legacy;
pub mod logging;
#[cfg(feature = "discord")]
pub mod stream_worker;
pub mod voice;
pub mod zoom;

/// Install the TLS provider before starting Matrix or calling services.
pub fn init_tls() -> anyhow::Result<()> {
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("could not initialize the TLS provider"))
}

/// Keeps the cookies Discord sets, and the account as last seen, in `root`
/// across restarts. A missing `root` is made readable only by its owner
/// first, as the Matrix session store asks of it; the caches' folders
/// would otherwise make it with the default permissions.
#[cfg(feature = "discord")]
pub fn keep_discord_files(root: &std::path::Path) {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    if let Err(error) = folder.create(root) {
        tracing::warn!(%error, "could not create the data folder");
    }
    icebreak_discord_api::cache::keep_in(root.to_path_buf());
    icebreak_discord_api::cookies::keep_in_cache();
}

/// Check linked native services without a session, network request or audio device.
pub async fn check_build() {
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    #[cfg(feature = "matrix")]
    icebreak_matrix::check_build();
    #[cfg(feature = "discord")]
    {
        let _ = icebreak_discord_voice_net::voice::live_microphone();
        check_opus();
    }
}

/// Encodes a tone with Opus and decodes it again. Discord calls' Opus is the
/// libopus inside libwebrtc's archive, called directly, so this checks it
/// links and works on each platform.
#[cfg(feature = "discord")]
fn check_opus() {
    const RATE: u32 = 48_000;
    const FRAME: usize = RATE as usize / 50;
    let tone: Vec<f32> = (0..FRAME)
        .flat_map(|at| {
            let sample = 0.5 * (at as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin();
            [sample, sample]
        })
        .collect();
    let mut encoder = icebreak_discord_voice_net::opus::Encoder::new(
        2,
        icebreak_discord_voice_net::opus::Application::Audio,
        128_000,
    )
    .expect("an Opus encoder");
    let mut decoder = icebreak_discord_voice_net::opus::Decoder::new(2).expect("an Opus decoder");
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
