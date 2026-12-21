//! The network crates' answers to what the areas ask of no account: the
//! table `icebreak_app_state::state::NetworkTaps`, filled from the networks
//! this build has.

use std::sync::OnceLock;

use icebreak_app_state::state::NetworkTaps;
use icebreak_model::network::NetworkInfo;

/// The networks a build carries when no program registered any, as in
/// tests: core's features name them for those.
static BUILT: &[&NetworkInfo] = &[
    #[cfg(feature = "discord")]
    &icebreak_model::network::DISCORD,
    #[cfg(feature = "matrix")]
    &icebreak_model::network::MATRIX,
];

/// The networks this build signs in to: those the program registered, or
/// the ones its tests are built with.
fn networks() -> &'static [&'static NetworkInfo] {
    static REGISTERED: OnceLock<&'static [&'static NetworkInfo]> = OnceLock::new();
    let registered = crate::chat::registered();
    if registered.is_empty() {
        return BUILT;
    }
    // Made once, and kept for the program's life, as the taps are.
    REGISTERED.get_or_init(|| {
        let infos: Box<[&'static NetworkInfo]> =
            registered.iter().map(|network| network.info()).collect();
        Box::leak(infos)
    })
}

/// The table for this build: Discord's readers and codecs where it has
/// Discord, nothing where it doesn't.
pub(crate) fn network_taps() -> NetworkTaps {
    #[cfg(feature = "discord")]
    return NetworkTaps {
        networks: networks(),
        invite_code: icebreak_discord_proto::invite::typed_code,
        not_a_server: |error| error == icebreak_discord_proto::invite::NOT_A_SERVER,
        on_network_site: icebreak_discord_proto::link::on_discord,
        #[cfg(feature = "plugins")]
        plugins: plugins::codecs(),
    };
    #[cfg(not(feature = "discord"))]
    NetworkTaps {
        networks: networks(),
        ..icebreak_app_state::state::NO_NETWORK_TAPS
    }
}

#[cfg(all(feature = "discord", feature = "plugins"))]
mod plugins {
    use icebreak_app_state::state::{PluginCodecs, VoiceEncoder};
    use icebreak_discord_voice_net::opus;

    struct Opus(opus::Encoder);

    impl VoiceEncoder for Opus {
        fn encode_float(&mut self, frame: &[f32], packet: &mut [u8]) -> anyhow::Result<usize> {
            self.0.encode_float(frame, packet)
        }
    }

    pub(super) fn codecs() -> PluginCodecs {
        PluginCodecs {
            opus_encoder: Some(|bitrate| {
                let encoder = opus::Encoder::new(1, opus::Application::Voice, bitrate)?;
                Ok(Box::new(Opus(encoder)))
            }),
            sound_decode: Some(icebreak_discord_voice::soundboard::decode),
            sound_stream: Some(|data, each| icebreak_discord_voice::soundboard::stream(data, each)),
            watch_messages: icebreak_discord_text::discord_text::watch_messages,
            read_emoji: Some(icebreak_discord_text::discord_text::expressions::read_emoji),
            read_sticker: Some(icebreak_discord_text::discord_text::expressions::read_sticker),
        }
    }
}
