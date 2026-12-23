//! The networks' answers to what the areas ask of no account: the table
//! `icebreak_app_state::state::NetworkTaps`, filled from the networks the
//! program registered, through their [`Network`](BackendNetwork) trait.

use std::sync::OnceLock;

use crate::chat::Networks;
use icebreak_app_state::state::NetworkTaps;
use icebreak_model::network::{Network, NetworkInfo};
use icebreak_protocol::backend::{
    Network as BackendNetwork, SettingSpec, SettingValue, SignInFlow,
};

/// The networks listed when no program registered any, as in tests: the
/// fixtures' network, or those `ICEBREAK_TEST_NETWORKS` names by id, such as
/// `discord,matrix`, as `scripts/check --matrix` runs them.
fn unregistered() -> &'static [&'static NetworkInfo] {
    static LISTED: OnceLock<&'static [&'static NetworkInfo]> = OnceLock::new();
    LISTED.get_or_init(|| {
        #[cfg(any(test, feature = "test-fixtures"))]
        if let Ok(ids) = std::env::var("ICEBREAK_TEST_NETWORKS") {
            use icebreak_model::network::{DISCORD, FLUXER, MATRIX};
            // In the order the desktop program registers them: the sign-in
            // screen offers the first.
            let listed: Box<[&'static NetworkInfo]> = [&MATRIX, &DISCORD, &FLUXER]
                .into_iter()
                .filter(|info| ids.split(',').any(|id| id.trim() == info.id))
                .collect();
            return Box::leak(listed);
        }
        listed(&crate::chat::asked())
    })
}

/// The facts of `networks`, kept for the program's life, as the taps are.
fn listed(networks: &Networks) -> &'static [&'static NetworkInfo] {
    let infos: Box<[&'static NetworkInfo]> =
        networks.iter().map(|network| network.info()).collect();
    Box::leak(infos)
}

/// The networks this build signs in to: those the program registered, or
/// the ones its tests list.
fn networks() -> &'static [&'static NetworkInfo] {
    static REGISTERED: OnceLock<&'static [&'static NetworkInfo]> = OnceLock::new();
    let registered = crate::chat::registered();
    if registered.is_empty() {
        return unregistered();
    }
    REGISTERED.get_or_init(|| listed(&registered))
}

/// Asks `network`, if it is one of those [`asked`](crate::chat::asked).
pub(crate) fn with_network<T>(
    network: Network,
    ask: impl FnOnce(&dyn BackendNetwork) -> T,
) -> Option<T> {
    crate::chat::asked()
        .iter()
        .find(|found| found.info() == network.info())
        .map(|found| ask(found.as_ref()))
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

/// The invite code in what was typed, as the first network that reads one
/// has it.
fn invite_code(typed: &str) -> Option<&str> {
    crate::chat::asked()
        .iter()
        .find_map(|network| network.invite_code(typed))
}

fn not_a_server(error: &str) -> bool {
    crate::chat::asked()
        .iter()
        .any(|network| network.not_a_server(error))
}

fn on_network_site(url: &str) -> bool {
    crate::chat::asked()
        .iter()
        .any(|network| network.on_own_site(url))
}

/// The table for this program's networks.
pub(crate) fn network_taps() -> NetworkTaps {
    NetworkTaps {
        networks: networks(),
        sign_in,
        settings,
        apply_setting,
        invite_code,
        not_a_server,
        on_network_site,
        #[cfg(feature = "plugins")]
        plugins: plugins::codecs(),
    }
}

/// What a plugin uses of the networks, and the codecs no network owns.
#[cfg(feature = "plugins")]
mod plugins {
    use icebreak_app_plugins::codecs::{decode_sound, opus_encoder, stream_sound};
    use icebreak_app_state::state::{PluginCodecs, ReadPicture};
    use icebreak_model::network::Network;

    use super::with_network;

    fn watch_messages(watching: bool, kinds: u64) {
        for network in crate::chat::asked().iter() {
            network.watch_messages(watching, kinds);
        }
    }

    fn emoji_reader(network: Network) -> Option<ReadPicture> {
        with_network(network, |found| found.emoji_reader()).flatten()
    }

    fn sticker_reader(network: Network) -> Option<ReadPicture> {
        with_network(network, |found| found.sticker_reader()).flatten()
    }

    pub(super) fn codecs() -> PluginCodecs {
        PluginCodecs {
            opus_encoder: Some(opus_encoder),
            sound_decode: Some(decode_sound),
            sound_stream: Some(stream_sound),
            watch_messages,
            emoji_reader,
            sticker_reader,
        }
    }
}
