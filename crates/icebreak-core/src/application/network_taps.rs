//! The network crates' answers to what the areas ask of no account: the
//! table `icebreak_app_state::state::NetworkTaps`, filled from the networks
//! this build has.

use std::sync::OnceLock;

use icebreak_app_state::state::NetworkTaps;
use icebreak_model::network::{Network, NetworkInfo};
use icebreak_protocol::backend::{
    Network as BackendNetwork, SettingSpec, SettingValue, SignInFlow,
};

/// The networks a build lists when no program registered any, as in tests:
/// Discord, where core has it, and in tests those `ICEBREAK_TEST_NETWORKS`
/// names by id, such as `discord,matrix`, as `scripts/check --matrix` runs
/// them.
fn unregistered() -> &'static [&'static NetworkInfo] {
    static LISTED: OnceLock<&'static [&'static NetworkInfo]> = OnceLock::new();
    LISTED.get_or_init(|| {
        #[cfg(any(test, feature = "test-fixtures"))]
        if let Ok(ids) = std::env::var("ICEBREAK_TEST_NETWORKS") {
            let listed: Box<[&'static NetworkInfo]> = icebreak_model::network::NETWORKS
                .iter()
                .copied()
                .filter(|info| ids.split(',').any(|id| id.trim() == info.id))
                .collect();
            return Box::leak(listed);
        }
        static BUILT: &[&NetworkInfo] = &[
            #[cfg(feature = "discord")]
            &icebreak_model::network::DISCORD,
        ];
        BUILT
    })
}

/// The networks this build signs in to: those the program registered, or
/// the ones its tests list.
fn networks() -> &'static [&'static NetworkInfo] {
    static REGISTERED: OnceLock<&'static [&'static NetworkInfo]> = OnceLock::new();
    let registered = crate::chat::registered();
    if registered.is_empty() {
        return unregistered();
    }
    // Made once, and kept for the program's life, as the taps are.
    REGISTERED.get_or_init(|| {
        let infos: Box<[&'static NetworkInfo]> =
            registered.iter().map(|network| network.info()).collect();
        Box::leak(infos)
    })
}

/// Asks the registered network, or in tests, which register none, Discord
/// where core has it.
fn with_network<T>(network: Network, ask: impl FnOnce(&dyn BackendNetwork) -> T) -> Option<T> {
    let registered = crate::chat::registered();
    if let Some(found) = registered
        .iter()
        .find(|found| found.info() == network.info())
    {
        return Some(ask(found.as_ref()));
    }
    #[cfg(feature = "discord")]
    if registered.is_empty() && network == Network::Discord {
        return Some(ask(&icebreak_discord_text::network::DiscordNetwork));
    }
    None
}

/// How the network adds an account; in tests, which register none, a
/// stand-in form for the networks core can't name.
fn sign_in(network: Network) -> Option<&'static SignInFlow> {
    let found = with_network(network, |found| found.sign_in());
    #[cfg(any(test, feature = "test-fixtures"))]
    if found.is_none() && crate::chat::registered().is_empty() {
        return Some(&stand_in::FORM);
    }
    found
}

/// What the network lets the person set.
fn settings(network: Network) -> &'static [SettingSpec] {
    with_network(network, |found| found.settings()).unwrap_or(&[])
}

/// Applies one of the network's settings.
fn apply_setting(network: Network, key: &str, value: &SettingValue) -> Result<(), String> {
    with_network(network, |found| found.apply(key, value)).unwrap_or(Ok(()))
}

/// The sign-in tests give a network core can't name: a form shaped like
/// Matrix's.
#[cfg(any(test, feature = "test-fixtures"))]
mod stand_in {
    use icebreak_protocol::backend::{FieldKind, SignInField, SignInFlow, SignInStep};

    pub(super) static FORM: SignInFlow = SignInFlow {
        intro: "Use your existing account.",
        warning: None,
        kept: None,
        steps: &[SignInStep::Form {
            fields: &[
                SignInField {
                    key: "homeserver",
                    label: "HOMESERVER",
                    kind: FieldKind::Url,
                    placeholder: "",
                    initial: "https://example.org",
                },
                SignInField {
                    key: "username",
                    label: "USER",
                    kind: FieldKind::Text,
                    placeholder: "@you:example.org",
                    initial: "",
                },
                SignInField {
                    key: "password",
                    label: "PASSWORD",
                    kind: FieldKind::Password,
                    placeholder: "",
                    initial: "",
                },
            ],
            submit: "Sign in",
            note: None,
            link: None,
        }],
        beside: false,
    };
}

/// The table for this build: Discord's readers and codecs where it has
/// Discord, nothing where it doesn't.
pub(crate) fn network_taps() -> NetworkTaps {
    #[cfg(feature = "discord")]
    return NetworkTaps {
        networks: networks(),
        sign_in,
        settings,
        apply_setting,
        invite_code: icebreak_discord_proto::invite::typed_code,
        not_a_server: |error| error == icebreak_discord_proto::invite::NOT_A_SERVER,
        on_network_site: icebreak_discord_proto::link::on_discord,
        #[cfg(feature = "plugins")]
        plugins: plugins::codecs(),
    };
    #[cfg(not(feature = "discord"))]
    NetworkTaps {
        networks: networks(),
        sign_in,
        settings,
        apply_setting,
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
