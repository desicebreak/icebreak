use super::*;

impl Capability {
    /// Every capability, in the order the review dialog lists them.
    ///
    /// The list stays whole even for a capability nothing checks: a manifest an
    /// older version wrote still parses, and the declared list is filtered where
    /// it is read, so a stored name reads back as itself. See
    /// [`Capability::is_implemented`].
    pub const ALL: [Capability; 63] = [
        Capability::Storage,
        Capability::MessagesRead,
        Capability::MessagesIntercept,
        Capability::MessagesSend,
        Capability::MessagesSendBackground,
        Capability::MessagesRetain,
        Capability::MessagesFilter,
        Capability::PeopleRead,
        Capability::ServersRead,
        Capability::ServersManage,
        Capability::PresenceWrite,
        Capability::NotificationsManage,
        Capability::TypingIntercept,
        Capability::UploadsIntercept,
        Capability::MediaRead,
        Capability::FilesSave,
        Capability::FilesOpen,
        Capability::VoiceRead,
        Capability::VoiceControl,
        Capability::VoiceCamera,
        Capability::VoiceScreen,
        Capability::AudioPlay,
        Capability::AudioSpeak,
        Capability::Microphone,
        Capability::Notifications,
        Capability::ClipboardWrite,
        Capability::UiModify,
        Capability::Network,
        Capability::NetworkLocal,
        Capability::OpenApp,
        Capability::MessagesAttach,
        Capability::MessagesSendAgent,
        Capability::FsFolder,
        Capability::FsFull,
        Capability::NetAny,
        Capability::NetSocket,
        Capability::NetListen,
        Capability::ActivitySet,
        Capability::ProfileWrite,
        Capability::Keybinds,
        Capability::SoundsReplace,
        Capability::MessagesSearch,
        Capability::DraftsRead,
        Capability::AccountSessions,
        Capability::SpotifyControl,
        Capability::LinksOffer,
        Capability::WindowTitle,
        Capability::SwitcherRank,
        Capability::AppTiming,
        Capability::RelationshipsRead,
        Capability::ImagesWeb,
        Capability::ActivityRead,
        Capability::OAuthLogin,
        Capability::Overlay,
        Capability::NotificationsIntercept,
        Capability::RelationshipsWrite,
        Capability::ChannelsDecorate,
        Capability::ServersArrange,
        Capability::StartupOpen,
        Capability::PrivacyOverride,
        Capability::UiLock,
        Capability::VoiceSoundboard,
        Capability::KeysRead,
    ];

    /// Whether anything in this build looks at this capability.
    ///
    /// One isn't looked at: `microphone` has no path behind it yet — the
    /// design is `docs/plugins/audio-processing.md` — so a manifest may still
    /// name it and reading it leaves it out. The review dialog lists what a
    /// manifest declares, and a line promising a recording with nothing behind
    /// it is worse than a short list.
    ///
    /// `typing.intercept` and `uploads.intercept` stay: they are what
    /// `typing.pre_send` and `attachment.pre_upload` ask for, and the chain
    /// those hooks run is picked by them.
    pub fn is_implemented(self) -> bool {
        true
    }

    /// Whether this is one of the powerful tier: abilities past the sandbox's
    /// usual walls, which the person turns on in Settings → Plugins → Advanced
    /// before any plugin may use one, confirms in a red install dialog, and
    /// allows again the first time each is used (`docs/plugins/permissions.md`).
    pub fn is_powerful(self) -> bool {
        matches!(
            self,
            Capability::MessagesSendAgent
                | Capability::FsFolder
                | Capability::FsFull
                | Capability::NetAny
                | Capability::NetSocket
                | Capability::NetListen
        )
    }

    /// Whether the person is asked, the first time a plugin uses it, before
    /// it does anything: the powerful tier; `profile.write`, which changes
    /// what everyone sees on the account; and the microphone, the camera and
    /// the screen, which show what is around the person. Only the powerful
    /// tier also waits for the switch in Advanced.
    pub fn asks_first(self) -> bool {
        self.is_powerful()
            || matches!(
                self,
                Capability::ProfileWrite
                    | Capability::Microphone
                    | Capability::VoiceCamera
                    | Capability::VoiceScreen
            )
    }

    /// The name written in a manifest.
    pub fn as_str(self) -> &'static str {
        match self {
            Capability::Storage => "storage",
            Capability::MessagesRead => "messages.read",
            Capability::MessagesIntercept => "messages.intercept",
            Capability::MessagesSend => "messages.send",
            Capability::MessagesSendBackground => "messages.send.background",
            Capability::MessagesRetain => "messages.retain",
            Capability::MessagesFilter => "messages.filter",
            Capability::PeopleRead => "people.read",
            Capability::ServersRead => "servers.read",
            Capability::ServersManage => "servers.manage",
            Capability::PresenceWrite => "presence.write",
            Capability::NotificationsManage => "notifications.manage",
            Capability::TypingIntercept => "typing.intercept",
            Capability::UploadsIntercept => "uploads.intercept",
            Capability::MediaRead => "media.read",
            Capability::FilesSave => "files.save",
            Capability::FilesOpen => "files.open",
            Capability::VoiceRead => "voice.read",
            Capability::VoiceControl => "voice.control",
            Capability::VoiceCamera => "voice.camera",
            Capability::VoiceScreen => "voice.screen",
            Capability::AudioPlay => "audio.play",
            Capability::AudioSpeak => "audio.speak",
            Capability::Microphone => "microphone",
            Capability::Notifications => "notifications",
            Capability::ClipboardWrite => "clipboard.write",
            Capability::UiModify => "ui.modify",
            Capability::Network => "network",
            Capability::NetworkLocal => "network.local",
            Capability::OpenApp => "open.app",
            Capability::MessagesAttach => "messages.attach",
            Capability::MessagesSendAgent => "messages.send.agent",
            Capability::FsFolder => "fs.folder",
            Capability::FsFull => "fs.full",
            Capability::NetAny => "net.any",
            Capability::NetSocket => "net.socket",
            Capability::NetListen => "net.listen",
            Capability::ActivitySet => "activity.set",
            Capability::ProfileWrite => "profile.write",
            Capability::Keybinds => "keybinds",
            Capability::SoundsReplace => "sounds.replace",
            Capability::MessagesSearch => "messages.search",
            Capability::DraftsRead => "drafts.read",
            Capability::AccountSessions => "account.sessions",
            Capability::SpotifyControl => "spotify.control",
            Capability::LinksOffer => "links.offer",
            Capability::WindowTitle => "window.title",
            Capability::SwitcherRank => "switcher.rank",
            Capability::AppTiming => "app.timing",
            Capability::RelationshipsRead => "relationships.read",
            Capability::ImagesWeb => "images.web",
            Capability::ActivityRead => "activity.read",
            Capability::OAuthLogin => "oauth.login",
            Capability::Overlay => "overlay",
            Capability::NotificationsIntercept => "notifications.intercept",
            Capability::RelationshipsWrite => "relationships.write",
            Capability::ChannelsDecorate => "channels.decorate",
            Capability::ServersArrange => "servers.arrange",
            Capability::StartupOpen => "startup.open",
            Capability::PrivacyOverride => "privacy.override",
            Capability::UiLock => "ui.lock",
            Capability::VoiceSoundboard => "voice.soundboard",
            Capability::KeysRead => "keys.read",
        }
    }

    /// The line the consent dialog shows beside this capability.
    ///
    /// The four sentences in capitals are the ones the consent dialog shows in
    /// the danger tone; a caller decides how to draw them, not this crate.
    pub fn summary(self) -> &'static str {
        match self {
            Capability::Storage => "Keeps its own data",
            Capability::MessagesRead => "Reads your messages",
            Capability::MessagesIntercept => "Can change what you send",
            Capability::MessagesSend => "Can send messages as you",
            Capability::MessagesSendBackground => {
                "Sends messages automatically, without you doing anything. \
                 Automated sending can get your Discord account banned."
            }
            Capability::MessagesRetain => "Keeps messages after they're deleted",
            Capability::MessagesFilter => {
                "Can hide messages from you, or change what they say on your screen"
            }
            Capability::PeopleRead => "Reads people's profiles",
            Capability::ServersRead => "Reads server details",
            Capability::ServersManage => "Can change servers you manage",
            Capability::PresenceWrite => "Changes your status",
            Capability::NotificationsManage => "Can mute and mark things read",
            Capability::TypingIntercept => "Can hide that you're typing",
            Capability::UploadsIntercept => {
                "Can read and change files you upload, or send them somewhere else"
            }
            Capability::MediaRead => "Reads attachments and pictures",
            Capability::FilesSave => "Saves files where you choose",
            Capability::FilesOpen => "Reads files you pick for it",
            Capability::VoiceRead => "Sees your calls",
            Capability::VoiceControl => {
                "Changes your microphone, speakers and their volumes, and can join or leave calls for you"
            }
            Capability::VoiceCamera => {
                "Can turn on your camera in calls without asking you each time; you're asked the first time"
            }
            Capability::VoiceScreen => {
                "Can share your screen or a window in calls without asking you each time; you're asked the first time"
            }
            Capability::AudioPlay => "Plays sounds",
            Capability::AudioSpeak => "Speaks out loud",
            Capability::Microphone => {
                "Records your microphone when it asks, once you say yes, while a red bar says so"
            }
            Capability::Notifications => "Shows notifications",
            Capability::ClipboardWrite => {
                "Copy text to your clipboard when you click something in it."
            }
            Capability::UiModify => "Can change Icebreak's interface",
            Capability::Network => {
                "Connects to the sites it lists, and can have Discord open links to them as you"
            }
            Capability::NetworkLocal => "Connects to an app on this computer",
            Capability::OpenApp => "Opens other applications",
            Capability::MessagesAttach => "Sends files it makes with the messages it sends",
            Capability::MessagesSendAgent => {
                "Sends messages as you without you pressing a key, as an agent. Automated \
                 sending can get your Discord account banned."
            }
            Capability::FsFolder => "Can read the files in a folder you choose",
            Capability::FsFull => "Can read every file in your home folder",
            Capability::NetAny => "Can send your data to any website",
            Capability::NetSocket => "Can open raw connections to any server",
            Capability::NetListen => "Lets apps on this computer connect to it",
            Capability::ActivitySet => "Shows an activity of its own on your profile",
            Capability::ProfileWrite => {
                "Can change your bio, pronouns and custom status, once you say yes"
            }
            Capability::Keybinds => "Offers actions you can bind to keys",
            Capability::SoundsReplace => {
                "Replaces Icebreak's sounds with its own, and sets how loud they play"
            }
            Capability::MessagesSearch => "Searches your messages",
            Capability::DraftsRead => {
                "Reads what you type before you send it, and the drafts you left"
            }
            Capability::AccountSessions => "Sees the devices signed in to your account",
            Capability::SpotifyControl => "Sees and controls what your Spotify plays",
            Capability::LinksOffer => "Offers to open links you click in other apps",
            Capability::WindowTitle => "Adds a few words to the window's title",
            Capability::SwitcherRank => {
                "Sees what you search in the quick switcher, and can reorder it"
            }
            Capability::AppTiming => "Reads how long Icebreak took to start",
            Capability::RelationshipsRead => {
                "Sees friends being added and removed, friend requests, and who Discord ranks you closest to"
            }
            Capability::ImagesWeb => "Shows pictures from the sites it lists",
            Capability::ActivityRead => "Sees which game you're playing, even when you hide it",
            Capability::Overlay => "Draws moving pictures over Icebreak's window",
            Capability::VoiceSoundboard => {
                "Plays soundboard sounds into your calls, which everyone in the call hears"
            }
            Capability::RelationshipsWrite => {
                "Adds and removes friends, answers friend requests and makes friend invites"
            }
            Capability::NotificationsIntercept => {
                "Sees your notifications about messages and can change them, add buttons to them, keep them back or show them through Do Not Disturb"
            }
            Capability::StartupOpen => {
                "Opens a conversation or page of its choice when Icebreak starts"
            }
            Capability::PrivacyOverride => {
                "Can keep streamer mode off, even while you share your screen"
            }
            Capability::UiLock => {
                "Can cover Icebreak with a dialog you can't close until it lets you (turning the plugin off in Settings > Plugins always does)"
            }
            Capability::ServersArrange => {
                "Can rearrange your server list and its folders, on every device you use"
            }
            Capability::ChannelsDecorate => {
                "Marks, explains or hides rows in your channel list, the people in voice channels and the room in split view, and hears rows you drag beside the conversation"
            }
            Capability::OAuthLogin => {
                "Asks you to sign in to another site in your browser, and uses that account"
            }
            Capability::KeysRead => KEYS_READ,
        }
    }

    /// Whether the consent dialog shows this in the danger tone.
    pub fn is_dangerous(self) -> bool {
        matches!(
            self,
            Capability::MessagesIntercept
                | Capability::MessagesSendBackground
                | Capability::Microphone
                | Capability::VoiceCamera
                | Capability::VoiceScreen
                | Capability::UiModify
                | Capability::UiLock
                | Capability::KeysRead
        ) || self.is_powerful()
    }
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A host a plugin may reach, as a manifest writes it.
///
/// `api.example.com` is exact. `*.cdn.example.com` matches `cdn.example.com`
/// and any one name below it, and nothing wider: a bare `*` is refused, since a
/// plugin that may reach anywhere says nothing useful at install.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HostPattern(pub(super) Box<str>);

/// Why a string isn't a host pattern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostPatternError {
    /// `*` alone, or a `*` anywhere but the first label.
    BadWildcard,
    /// Not `name` or `name.name` and so on, of `a-z0-9-` labels.
    BadHost,
    /// Longer than [`HostPattern::MAX_LEN`].
    TooLong,
}

impl fmt::Display for HostPatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HostPatternError::BadWildcard => {
                f.write_str("a host may only start with `*.`; a bare `*` is refused")
            }
            HostPatternError::BadHost => {
                f.write_str("a host is dot-separated labels of a-z, 0-9 and hyphen")
            }
            HostPatternError::TooLong => {
                write!(f, "a host is at most {} bytes", HostPattern::MAX_LEN)
            }
        }
    }
}

impl std::error::Error for HostPatternError {}

impl HostPattern {
    /// The longest pattern accepted, in bytes.
    pub const MAX_LEN: usize = 253;

    /// Checks and takes a pattern.
    pub fn parse(text: &str) -> Result<Self, HostPatternError> {
        if text.len() > Self::MAX_LEN {
            return Err(HostPatternError::TooLong);
        }
        let (wildcard, host) = match text.strip_prefix("*.") {
            Some(rest) => (true, rest),
            None if text.contains('*') => return Err(HostPatternError::BadWildcard),
            None => (false, text),
        };
        if host.is_empty() || host.contains("..") || host.starts_with('.') || host.ends_with('.') {
            return Err(HostPatternError::BadHost);
        }
        if host.split('.').count() < 2 {
            return Err(HostPatternError::BadHost);
        }
        if !host
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
        {
            return Err(HostPatternError::BadHost);
        }
        if host
            .split('.')
            .any(|label| label.is_empty() || label.starts_with('-') || label.ends_with('-'))
        {
            return Err(HostPatternError::BadHost);
        }
        let text = if wildcard {
            format!("*.{host}")
        } else {
            host.to_owned()
        };
        Ok(HostPattern(text.into()))
    }

    /// Whether this pattern covers `host`, which is matched in lowercase.
    pub fn matches(&self, host: &str) -> bool {
        let host = host.to_ascii_lowercase();
        match self.0.strip_prefix("*.") {
            Some(base) => host == base || host.ends_with(&format!(".{base}")),
            None => host == self.0.as_ref(),
        }
    }

    /// The pattern as written in the manifest.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HostPattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for HostPattern {
    type Err = HostPatternError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

impl TryFrom<String> for HostPattern {
    type Error = HostPatternError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text)
    }
}

impl From<HostPattern> for String {
    fn from(pattern: HostPattern) -> String {
        pattern.0.into()
    }
}
