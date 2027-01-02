use super::*;

/// What Emoji asks of Discord. Each is followed by the server's emoji
/// again, as Discord's client fetches them after GUILD_EMOJIS_UPDATE.
#[derive(Clone, Debug)]
pub enum EmojiAction {
    Reload,
    /// A new emoji: its name and its picture, read for it.
    Upload {
        name: String,
        picture: PickedPicture,
    },
    Rename {
        id: String,
        name: String,
    },
    Delete(String),
}

/// What Stickers asks of Discord; each is followed by the stickers again.
#[derive(Clone, Debug)]
pub enum StickerAction {
    /// A new sticker: what the form says, and its file, read for it.
    Upload {
        form: StickerForm,
        file: PickedPicture,
    },
    Edit {
        id: String,
        form: StickerForm,
    },
    Delete(String),
}

/// A sticker's name, related emoji, as a Unicode emoji or a custom emoji's
/// id, and description, which may be empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickerForm {
    pub name: String,
    pub tags: String,
    pub description: String,
}

/// What Soundboard in Server Settings asks of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SoundAction {
    Upload {
        form: SoundForm,
        file: PickedSound,
    },
    Edit {
        id: String,
        form: SoundForm,
        emoji_id: Option<String>,
    },
    Delete(String),
}

/// A soundboard sound's editable fields: name (2-32 chars), volume percentage
/// (0-100), and optional emoji name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundForm {
    pub name: String,
    pub volume_pct: u8,
    pub emoji_name: Option<String>,
}

impl Default for SoundForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            volume_pct: 100,
            emoji_name: None,
        }
    }
}

/// An MP3 or OGG file validated and encoded as a data URI for upload.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickedSound {
    pub data_uri: String,
    pub size: usize,
}

/// Which members Members asks Discord for: those named like `text`, in an
/// order, Discord's `sort`, 0 for its own, that the column filters let
/// through, after a member's join time in Unix milliseconds and user id,
/// `limit` at most, 0 for Discord's chunk of 250.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MembersQuery {
    pub text: String,
    pub sort: u8,
    pub filter: Box<super::MembersFilter>,
    pub after: Option<(u64, String)>,
    pub limit: usize,
}

/// How many members Discord sends at a time, as its client asks: a chunk
/// this full may have more after it.
pub const MEMBERS_CHUNK: usize = 250;

impl MembersQuery {
    /// How many Discord is asked for.
    pub fn chunk(&self) -> usize {
        if self.limit == 0 {
            MEMBERS_CHUNK
        } else {
            self.limit
        }
    }
}

/// What Invites asks of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InvitesAction {
    /// The list again, as after making one.
    Reload,
    Revoke(String),
    /// Pause invites, DMs or both for some hours, or resume both.
    Pause {
        invites: bool,
        dms: bool,
        hours: u8,
    },
}

/// What Bans asks of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BansAction {
    /// The next batch, after a user's id; [`ServerEvent::BansLoaded`] follows.
    More(String),
    /// Bans of users named, or by id, as Discord's search finds them;
    /// [`ServerEvent::BansLoaded`] follows.
    Search(String),
    /// Lift a user's ban; [`ServerEvent::Unbanned`] follows.
    Unban(String),
    /// The newest entry of the audit log for a user's ban;
    /// [`ServerEvent::BanTraced`] follows.
    Trace(String),
}

/// What Roles does at once: each but [`RoleAction::Members`] and
/// [`RoleAction::FindMembers`] is followed by [`ServerEvent::ServerSettingsSaved`]
/// with the roles as they then stand.
#[derive(Clone, Debug)]
pub enum RoleAction {
    /// Make a role, "new role", and open it.
    Create,
    /// Copy a role, as its draft stands, as `name`, just below it, and
    /// open the copy.
    Duplicate {
        role: Box<RoleChange>,
        name: String,
    },
    Delete(String),
    /// The members holding a role; [`ServerEvent::RoleHolders`] follows.
    Members(String),
    /// Members whose names start with a text, for Add Members;
    /// [`ServerEvent::RoleCandidates`] follows.
    FindMembers(String),
    AddMembers {
        role: String,
        members: Vec<String>,
    },
    RemoveMember {
        role: String,
        member: String,
    },
}
