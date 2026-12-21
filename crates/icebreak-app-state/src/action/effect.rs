//! `Effect`: what the application asks of the backend, the sound and the window.

use crate::state::prelude::*;
use icebreak_protocol::{backend::Which, chat::Alert};

/// A Rich Presence button clicked on someone's activity card: whose it is,
/// the activity's session and application, by which Discord gives its
/// buttons' addresses, which button, whether the presence carried metadata
/// (which Discord's client then reads the address from rather than asking),
/// and the address it gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivityButtonPress {
    pub user: String,
    pub session: Option<String>,
    pub application: Option<String>,
    pub index: usize,
    pub metadata: bool,
    pub url: Option<String>,
}

/// An adapter executes these effects with the shared backend, then applies its events.
pub enum Effect {
    Start(Which),
    Backend(Command),
    /// Notify the person of a new message, if they aren't looking at Icebreak.
    Notify(Alert),
    /// Play one of Icebreak's sounds, as the person set them.
    Sound(icebreak_audio::sounds::Sound),
    /// [`Effect::Sound`] at a share of its loudness, from 0 to 1: a plugin's
    /// `audio.play_builtin` at its volume.
    SoundAt(icebreak_audio::sounds::Sound, f32),
    /// List the system's audio devices for the preview, then report them
    /// through [`Application::preview_devices`].
    ListDevices,
    /// Link a Discord account by QR code, with `crate::discord_link::run`,
    /// reporting through `Application::linking`; this replaces any linking
    /// under way. The same with a pasted token. Stop linking.
    LinkDiscord,
    LinkDiscordToken(String),
    StopDiscordLink,
    /// Keep the Discord logins in a file only the person's user reads from
    /// now on, with `crate::discord_link::keep_login_in_file`, before the
    /// link that follows.
    KeepDiscordLoginInFile,
    /// Open this web page in the browser.
    OpenPage(String),
    /// Ask before opening this address outside Icebreak, as a masked link
    /// does: a Rich Presence button's, which Discord's client opens as
    /// untrusted.
    AskToOpen(String),
    /// Put this picture, a file as it was downloaded, on the clipboard.
    CopyPicture(Vec<u8>),
    /// Put this text on the clipboard, for a plugin that asked with
    /// `clipboard.write`.
    #[cfg(feature = "plugins")]
    CopyText(String),
    /// Ask the person before opening this link for a plugin: `open.url`,
    /// whose every link is confirmed (PLAN.md 9.1, `open.app`). `plugin` is
    /// the name the question shows, with the plugin's id beside it.
    #[cfg(feature = "plugins")]
    ConfirmOpen {
        url: String,
        plugin: String,
    },
    /// Film for a preview call with the camera with this id, or the first,
    /// into this feed; or stop filming.
    PreviewCamera(Option<(Option<String>, icebreak_model::picture::Feed)>),
    /// Something the plugin system did, for the interface to show; see
    /// [`state::plugins::Effect`].
    #[cfg(feature = "plugins")]
    Plugin(crate::state::plugins::Effect),
}
