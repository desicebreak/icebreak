//! What the areas ask of the networks' crates that no account answers: how
//! a network writes its invites and links, and, with plugins, the codecs a
//! plugin records and plays sounds with and its feed of messages.
//!
//! The assembler fills the table once with `icebreak_core::application::install`,
//! from the network crates the build has, so no area names one. Until then,
//! and in a build without them, each answers as a build with no network
//! would: no invite read, no site of its own, no codec.

#[cfg(feature = "plugins")]
use std::path::Path;
use std::sync::OnceLock;

use icebreak_model::network::{Network, NetworkInfo};
use icebreak_protocol::backend::{SettingSpec, SettingValue, SignInFlow};

#[cfg(feature = "plugins")]
use icebreak_protocol::chat::PickedPicture;

/// The table; see the module's documentation.
pub struct NetworkTaps {
    /// The networks this build signs in to, Discord's first.
    pub networks: &'static [&'static NetworkInfo],
    /// How a network adds an account, as the sign-in screen draws it.
    pub sign_in: fn(Network) -> Option<&'static SignInFlow>,
    /// What a network lets the person set, for Settings → Networks.
    pub settings: fn(Network) -> &'static [SettingSpec],
    /// Applies a network's setting; why it can't be used, if it can't.
    pub apply_setting: fn(Network, &str, &SettingValue) -> Result<(), String>,
    /// The invite code in what someone typed or pasted into Join a Server.
    pub invite_code: fn(&str) -> Option<&str>,
    /// Whether an invite lookup's error says the invite is to a friend or a
    /// group, rather than a server.
    pub not_a_server: fn(&str) -> bool,
    /// Whether an address is a page on the network's own web hosts, such as
    /// where it sends someone after authorizing an app.
    pub on_network_site: fn(&str) -> bool,
    #[cfg(feature = "plugins")]
    pub plugins: PluginCodecs,
}

/// Makes an Opus encoder of one channel at a bitrate, for a recording.
#[cfg(feature = "plugins")]
pub type MakeEncoder = fn(i32) -> anyhow::Result<Box<dyn VoiceEncoder>>;
/// Decodes a whole sound file other than a WAV into 48 kHz interleaved
/// stereo.
#[cfg(feature = "plugins")]
pub type DecodeSound = fn(&[u8]) -> anyhow::Result<Vec<i16>>;
/// Decodes a sound file other than a WAV into 48 kHz interleaved stereo, a
/// piece at a time, while `each` says to go on.
#[cfg(feature = "plugins")]
pub type StreamSound = fn(&[u8], &mut dyn FnMut(&[i16]) -> bool) -> anyhow::Result<()>;
/// Reads a picture as an emoji, or as a sticker, the network takes.
#[cfg(feature = "plugins")]
pub type ReadPicture = fn(&Path) -> Result<PickedPicture, String>;

/// What a plugin's recordings, sounds and feed use of the networks' crates.
#[cfg(feature = "plugins")]
pub struct PluginCodecs {
    pub opus_encoder: Option<MakeEncoder>,
    pub sound_decode: Option<DecodeSound>,
    pub sound_stream: Option<StreamSound>,
    /// Tells the network whether a plugin watches its messages, and which
    /// kinds.
    pub watch_messages: fn(bool, u64),
    pub read_emoji: Option<ReadPicture>,
    pub read_sticker: Option<ReadPicture>,
}

/// An audio encoder a recording writes its frames with.
#[cfg(feature = "plugins")]
pub trait VoiceEncoder: Send {
    /// Encodes a frame of samples into `packet`, answering its length.
    fn encode_float(&mut self, frame: &[f32], packet: &mut [u8]) -> anyhow::Result<usize>;
}

/// The table before the assembler fills it, and in a build without networks.
pub const NO_NETWORK_TAPS: NetworkTaps = NetworkTaps {
    networks: &[],
    sign_in: |_| None,
    settings: |_| &[],
    apply_setting: |_, _, _| Ok(()),
    invite_code: |_| None,
    not_a_server: |_| false,
    on_network_site: |_| false,
    #[cfg(feature = "plugins")]
    plugins: PluginCodecs {
        opus_encoder: None,
        sound_decode: None,
        sound_stream: None,
        watch_messages: |_, _| {},
        read_emoji: None,
        read_sticker: None,
    },
};

static NETWORK: OnceLock<NetworkTaps> = OnceLock::new();

/// Fills the table; the first call wins, so it may be made again.
pub fn install_network_taps(taps: NetworkTaps) {
    let _ = NETWORK.set(taps);
}

/// The table, as the assembler filled it.
pub fn network_taps() -> &'static NetworkTaps {
    NETWORK.get().unwrap_or(&NO_NETWORK_TAPS)
}
