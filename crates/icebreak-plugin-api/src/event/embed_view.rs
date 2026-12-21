use super::*;

/// One embed of a message, or one `discord.unfurl` answered: its text and
/// where it leads. `kind` and the pictures come with an unfurl.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmbedView {
    #[serde(default, rename = "type", skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub footer: String,
    /// The bar's colour, `0xRRGGBB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<u32>,
    /// A video's poster leads to it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
}

/// A sticker a message carries: its Discord id, which a sticker read or a
/// menu row names, and its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerView {
    pub id: String,
    pub name: String,
}

impl StickerView {
    /// A sticker's id, read from its picture's address
    /// (`…/stickers/<id>.png`).
    pub fn id_of(url: &str) -> Option<&str> {
        let tail = url.split("/stickers/").nth(1)?;
        let id = tail.split(['.', '?', '/']).next()?;
        (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())).then_some(id)
    }
}

/// A person, as every call and event names them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonView {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Whether this is the account's own.
    #[serde(default)]
    pub own: bool,
    #[serde(default)]
    pub bot: bool,
    /// The address of their avatar, a Discord CDN `https` address an image
    /// cell can show as it is, when Icebreak has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
}

/// A file attached to a message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachmentView {
    pub id: String,
    pub name: String,
    pub bytes: u64,
    /// A `discord://` or `matrix://` reference, which `media.get` reads; never
    /// an authenticated URL, since a plugin gets no token.
    pub media: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
}

/// A room a plugin can be shown or told about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomView {
    pub id: String,
    pub name: String,
    pub network: Network,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default)]
    pub dm: bool,
    /// A DM with several people, a group chat, rather than one other person.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub group: bool,
    /// Age-restricted: Discord's NSFW channel.
    #[serde(default)]
    pub nsfw: bool,
    /// A Discord channel category itself, which `rooms.get` answers by its
    /// id: its `name` is the category's, and nothing is ever said in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub category: bool,
    /// The Discord category a channel is listed under, by its id (what
    /// `rooms.get` and the `category` menu target name it with) and its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_name: Option<String>,
    /// Who is in it now, for a voice channel or a DM's call, as the sidebar
    /// shows them without joining: no one speaks here, since only the call
    /// this account is in says who talks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voice: Vec<crate::call::VoicePerson>,
    /// Messages here this account hasn't read, as the sidebar counts them
    /// (Discord says whether there are any, not how many, so a Discord room
    /// says 1), and those that mention it, as the badge on its row counts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unread: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mentions: u64,
    /// Muted in the account's notification settings.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    /// What kind of room it is, as its icon in the sidebar says: `text`,
    /// `voice`, `stage`, `announcement`, `forum`, `media`, `rules`, `thread`
    /// (a thread or a forum post, listed under its `parent`), `dm`, `group`
    /// or `category`. Empty from a build before round 20.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
    /// The channel or forum a thread is listed under, by room id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// The most people a Discord voice channel takes, when it has a limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_limit: Option<u8>,
    /// This account may not read it, or may not join its call, as the lock
    /// on its icon says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// Age-restricted, which a warning sign on its icon shows.
    /// Readable, but this account may not send here (an announcement
    /// channel it doesn't manage, a message request).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub read_only: bool,
    /// Everyone else in a group DM, by bare id, as Discord lists them:
    /// `people.get` says who they are. Empty for every other room.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// A category folded shut in the channel list on this device, as the
    /// person left it (the fold is the window's, not Discord's). Only a
    /// category says it; the rooms are published again when a fold changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub collapsed: bool,
    /// A channel whose category is folded shut on this device.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub category_collapsed: bool,
}

#[cfg(test)]
pub(super) mod sticker_tests {
    use super::StickerView;

    #[test]
    fn a_stickers_id_is_read_from_its_address() {
        assert_eq!(
            StickerView::id_of("https://media.discordapp.net/stickers/8.gif?size=160"),
            Some("8")
        );
        assert_eq!(
            StickerView::id_of("https://cdn.discordapp.com/stickers/9.json"),
            Some("9")
        );
        assert_eq!(StickerView::id_of("https://example.com/cat.png"), None);
    }
}
