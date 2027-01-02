use super::*;

/// This account's profile as its editor shows it, in a Discord server or
/// its main one: what it set, each empty where it goes by `fallback`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnProfile {
    /// The server nickname, or the display name.
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    /// The addresses of its avatar and banner, when set; see
    /// [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
    pub banner: Option<String>,
    /// The main profile's banner colour; a server has none of its own.
    pub accent: Option<u32>,
    /// What shows where a field is empty: in a server, the main profile;
    /// in the main profile, the username and Discord's default avatar.
    pub fallback: Profile,
}

/// A picture of a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilePicture {
    Avatar,
    Banner,
}

/// A picture chosen for a profile: the file Discord takes, by its type and
/// bytes, and a preview at the size the editor shows it.
#[derive(Clone, Debug)]
pub struct PickedPicture {
    pub mime: &'static str,
    pub data: Arc<[u8]>,
    pub preview: Arc<Picture>,
}

/// The preview is drawn from the same file.
impl PartialEq for PickedPicture {
    fn eq(&self, other: &Self) -> bool {
        self.mime == other.mime && self.data == other.data
    }
}

impl Eq for PickedPicture {}

/// What changes in this account's profile: each field that does, a
/// picture to `None` to go by [`OwnProfile::fallback`] again, as an empty
/// text does.
#[derive(Clone, Debug, Default)]
pub struct ProfileChange {
    /// The server nickname, or the display name.
    pub name: Option<String>,
    pub pronouns: Option<String>,
    pub bio: Option<String>,
    pub avatar: Option<Option<PickedPicture>>,
    pub banner: Option<Option<PickedPicture>>,
    /// The main profile's banner colour, `None` for Discord's default.
    pub accent: Option<Option<u32>>,
    /// The main profile's two theme colours, `None` for none.
    pub theme: Option<Option<[u32; 2]>>,
    /// The main profile's name style, `None` for none.
    pub name_style: Option<Option<NameStyle>>,
    /// The server whose tag the main profile wears, `None` for no tag.
    pub primary_server: Option<Option<String>>,
}

/// A change to how the Discord account stands with someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationshipChange {
    Unfriend,
    Block,
    Unblock,
    /// Discord hides an ignored user's messages and quiets their DMs, and
    /// doesn't tell them.
    Ignore,
    Unignore,
}

/// A change to a member of a Discord server, which their server's
/// permissions and role hierarchy allow; see
/// `Application::member_choices`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MemberChange {
    /// Their nickname in the server; empty resets it.
    Nickname(String),
    /// Give them a role, or take it away.
    Role {
        role: String,
        add: bool,
    },
    /// Time them out until then, in Unix milliseconds, or with none end
    /// their timeout. The reason goes to the server's audit log.
    Timeout {
        until_ms: Option<u64>,
        reason: String,
    },
    Kick {
        reason: String,
    },
    /// Ban them, deleting what they wrote in the last `delete_seconds`.
    Ban {
        delete_seconds: u32,
        reason: String,
    },
    /// Mute or deafen them in the server's voice channels, or undo it.
    ServerMute(bool),
    ServerDeafen(bool),
    /// Move them to another voice channel of the server, by its room id,
    /// or with none disconnect them from voice.
    Move(Option<String>),
}
