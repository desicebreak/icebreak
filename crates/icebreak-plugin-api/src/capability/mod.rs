//! What a plugin may do, and the hosts it may reach.
//!
//! A manifest declares these, the review dialog shows them, and both the parent
//! and the helper refuse anything not declared. Nothing here names a person or
//! a token: a capability opens a group of calls, and the calls themselves are
//! checked again where they run.

use std::fmt;

use serde::{Deserialize, Serialize};

mod capability_more;
mod permissions;

pub use capability_more::*;
pub use permissions::*;

/// The sentence `keys.read` shows, in the danger tone: a plugin that hears
/// every key pressed in the window could rebuild what is typed there.
pub const KEYS_READ: &str =
    "Sees which keys you press anywhere in Icebreak (not what you type into other apps)";

/// One ability a manifest may declare.
///
/// The names are public API: they are written in manifests, stored in
/// `grants.json`, and shown at install.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Its own key-value store.
    #[serde(rename = "storage")]
    Storage,
    /// Message events and history queries.
    #[serde(rename = "messages.read")]
    MessagesRead,
    /// Change or cancel outgoing messages.
    #[serde(rename = "messages.intercept")]
    MessagesIntercept,
    /// Send, within limits.
    #[serde(rename = "messages.send")]
    MessagesSend,
    /// Send without a recent user gesture. Reviewed as exceptional.
    #[serde(rename = "messages.send.background")]
    MessagesSendBackground,
    /// Keep deleted messages visible.
    #[serde(rename = "messages.retain")]
    MessagesRetain,
    /// Hide messages from view.
    #[serde(rename = "messages.filter")]
    MessagesFilter,
    /// Profiles, members, friends, presence.
    #[serde(rename = "people.read")]
    PeopleRead,
    /// Servers, channels, roles, permissions.
    #[serde(rename = "servers.read")]
    ServersRead,
    /// Actions the person already has permission for, on their servers.
    #[serde(rename = "servers.manage")]
    ServersManage,
    /// Status, custom status, activity.
    #[serde(rename = "presence.write")]
    PresenceWrite,
    /// Mute, mark as read.
    #[serde(rename = "notifications.manage")]
    NotificationsManage,
    /// Stop the typing indicator being sent.
    #[serde(rename = "typing.intercept")]
    TypingIntercept,
    /// Rename or strip files before upload.
    #[serde(rename = "uploads.intercept")]
    UploadsIntercept,
    /// Bytes of attachments, avatars and emoji.
    #[serde(rename = "media.read")]
    MediaRead,
    /// Save through the native dialog.
    #[serde(rename = "files.save")]
    FilesSave,
    /// Read a file the person picks in the native dialog, copied for it.
    #[serde(rename = "files.open")]
    FilesOpen,
    /// Voice state and who is speaking.
    #[serde(rename = "voice.read")]
    VoiceRead,
    /// Change the microphone, the speakers, their volumes and noise
    /// suppression; join and leave calls; turn the camera off and stop a
    /// share. Turning the camera on and sharing the screen are
    /// [`Capability::VoiceCamera`] and [`Capability::VoiceScreen`].
    #[serde(rename = "voice.control")]
    VoiceControl,
    /// Turn this account's camera on in a call, or share a camera as a
    /// stream, without the person clicking: asked about the first time.
    #[serde(rename = "voice.camera")]
    VoiceCamera,
    /// Share a screen or a window in a call without the person picking it:
    /// asked about the first time.
    #[serde(rename = "voice.screen")]
    VoiceScreen,
    /// Play a sound.
    #[serde(rename = "audio.play")]
    AudioPlay,
    /// Speak text through the OS.
    #[serde(rename = "audio.speak")]
    AudioSpeak,
    /// Record from the microphone.
    #[serde(rename = "microphone")]
    Microphone,
    /// OS notifications.
    #[serde(rename = "notifications")]
    Notifications,
    /// Write to the clipboard on a gesture.
    #[serde(rename = "clipboard.write")]
    ClipboardWrite,
    /// Change, hide or replace named parts of the interface.
    #[serde(rename = "ui.modify")]
    UiModify,
    /// HTTPS to the hosts the manifest lists, and to no other.
    ///
    /// The hosts themselves are checked against [`Permissions::network`]; this
    /// capability only says the plugin means to use the network at all.
    #[serde(rename = "network")]
    Network,
    /// One exact loopback port, which the manifest names.
    #[serde(rename = "network.local")]
    NetworkLocal,
    /// Open other applications through listed URI schemes.
    #[serde(rename = "open.app")]
    OpenApp,
    /// Send a file from the plugin's chosen folder with a message.
    #[serde(rename = "messages.attach")]
    MessagesAttach,
    /// Send without a keystroke, as an agent, at the rate the manifest names.
    /// Powerful: see [`Capability::is_powerful`].
    #[serde(rename = "messages.send.agent")]
    MessagesSendAgent,
    /// Read, or read and write, one folder the person picks. Powerful.
    #[serde(rename = "fs.folder")]
    FsFolder,
    /// Read, or read and write, the home folder or the whole disk. Powerful.
    #[serde(rename = "fs.full")]
    FsFull,
    /// HTTPS to any public host, not only the ones the manifest lists. Powerful.
    #[serde(rename = "net.any")]
    NetAny,
    /// Raw TCP or WebSocket connections out. Powerful.
    #[serde(rename = "net.socket")]
    NetSocket,
    /// Serve on this computer's loopback, behind a token. Powerful.
    #[serde(rename = "net.listen")]
    NetListen,
    /// Show an activity of its own on the account's presence: a name, two
    /// lines, timestamps, pictures and buttons, as Rich Presence does.
    #[serde(rename = "activity.set")]
    ActivitySet,
    /// Change the account's bio, pronouns and custom status, after the person
    /// says yes the first time.
    #[serde(rename = "profile.write")]
    ProfileWrite,
    /// Name actions the person can bind to keys in Settings → Keybinds. The
    /// plugin hears that its action ran, never which key, nor any other key.
    #[serde(rename = "keybinds")]
    Keybinds,
    /// Play its own sounds in place of Icebreak's for the events it names.
    #[serde(rename = "sounds.replace")]
    SoundsReplace,
    /// Search messages through Discord's search, as the search box does.
    #[serde(rename = "messages.search")]
    MessagesSearch,
    /// Read the drafts the person left unsent in the composer.
    #[serde(rename = "drafts.read")]
    DraftsRead,
    /// List the devices signed in to the account, read-only.
    #[serde(rename = "account.sessions")]
    AccountSessions,
    /// Read and control the linked Spotify account's playback.
    #[serde(rename = "spotify.control")]
    SpotifyControl,
    /// Offer to open a link the person clicked in an app, beside the leaving
    /// dialog's Visit site, for the link hosts the manifest lists.
    #[serde(rename = "links.offer")]
    LinksOffer,
    /// Add a few words to the end of the window's title.
    #[serde(rename = "window.title")]
    WindowTitle,
    /// See what the person searches in the quick switcher, and reorder or
    /// leave out what it found.
    #[serde(rename = "switcher.rank")]
    SwitcherRank,
    /// How long this start of Icebreak took, once, as `startup_timing`.
    #[serde(rename = "app.timing")]
    AppTiming,
    /// Friends added and removed, and friend requests, as they happen.
    #[serde(rename = "relationships.read")]
    RelationshipsRead,
    /// Show pictures from the HTTPS hosts the manifest lists in what it draws.
    #[serde(rename = "images.web")]
    ImagesWeb,
    /// The game Icebreak sees this account playing, as it starts and stops.
    #[serde(rename = "activity.read")]
    ActivityRead,
    /// Sign in to a service with the plugin's own app, in the browser, and
    /// use the account: the manifest's `oauth`.
    #[serde(rename = "oauth.login")]
    OAuthLogin,
    /// Draw a free-floating layer of its own pictures over the window.
    #[serde(rename = "overlay")]
    Overlay,
    /// See and change notifications about messages: `notification_pre_show`.
    #[serde(rename = "notifications.intercept")]
    NotificationsIntercept,
    /// Add and remove friends, answer friend requests, make friend invites.
    #[serde(rename = "relationships.write")]
    RelationshipsWrite,
    /// Mark rows of the channel list and the people under a voice channel:
    /// badges, a tooltip and buttons, or a row kept out of the list.
    #[serde(rename = "channels.decorate")]
    ChannelsDecorate,
    /// Rearrange the account's server list and its folders: move, rename,
    /// recolour, make and take apart folders, everywhere it's signed in.
    #[serde(rename = "servers.arrange")]
    ServersArrange,
    /// Open a conversation, or show one beside it, once as Icebreak starts,
    /// without the person's click: `discord.open_room` and `ui.open_beside`.
    #[serde(rename = "startup.open")]
    StartupOpen,
    /// Keep streamer mode off (`privacy.request` with `on: false`), even
    /// while the screen is shared or a capture app runs: what streamer mode
    /// covers then shows on stream. Holding it on needs only `ui.modify`.
    #[serde(rename = "privacy.override")]
    PrivacyOverride,
    /// Keep a dialog of its own over the window until it takes the dialog
    /// back: no close button, Escape and a click outside do nothing
    /// (`ui.open_dialog` with `lock`).
    #[serde(rename = "ui.lock")]
    UiLock,
    /// Play soundboard sounds into the call the account is in, as the
    /// soundboard's buttons do, which everyone there hears; and download a
    /// soundboard sound's file from Discord's CDN to play it here.
    #[serde(rename = "voice.soundboard")]
    VoiceSoundboard,
    /// Hear every key pressed and let go while an Icebreak window has the
    /// keyboard, wherever the focus is in it: `key_down` and `key_up`, the
    /// physical key and the name of a key that types nothing, never the
    /// character typed. Keys pressed in other apps never reach it.
    #[serde(rename = "keys.read")]
    KeysRead,
}

use std::str::FromStr;

#[cfg(test)]
mod tests;
