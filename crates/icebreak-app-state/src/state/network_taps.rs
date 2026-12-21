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

#[cfg(feature = "plugins")]
use icebreak_protocol::chat::PickedPicture;

/// The table; see the module's documentation.
pub struct NetworkTaps {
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

/// What a plugin's recordings, sounds and feed use of the networks' crates.
#[cfg(feature = "plugins")]
pub struct PluginCodecs {
    /// An Opus encoder of one channel at a bitrate, for a recording.
    pub opus_encoder: Option<fn(i32) -> anyhow::Result<Box<dyn VoiceEncoder>>>,
    /// Decodes a whole sound file other than a WAV into 48 kHz interleaved
    /// stereo.
    pub sound_decode: Option<fn(&[u8]) -> anyhow::Result<Vec<i16>>>,
    /// Decodes a sound file other than a WAV into 48 kHz interleaved
    /// stereo, a piece at a time, while `each` says to go on.
    pub sound_stream: Option<fn(&[u8], &mut dyn FnMut(&[i16]) -> bool) -> anyhow::Result<()>>,
    /// Tells the network whether a plugin watches its messages, and which
    /// kinds.
    pub watch_messages: fn(bool, u64),
    /// Reads a picture as an emoji, or as a sticker, the network takes.
    pub read_emoji: Option<fn(&Path) -> Result<PickedPicture, String>>,
    pub read_sticker: Option<fn(&Path) -> Result<PickedPicture, String>>,
}

/// An audio encoder a recording writes its frames with.
#[cfg(feature = "plugins")]
pub trait VoiceEncoder: Send {
    /// Encodes a frame of samples into `packet`, answering its length.
    fn encode_float(&mut self, frame: &[f32], packet: &mut [u8]) -> anyhow::Result<usize>;
}

/// The table before the assembler fills it, and in a build without networks.
pub const NO_NETWORK_TAPS: NetworkTaps = NetworkTaps {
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
