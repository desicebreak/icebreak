use super::*;

/// A message a search found, and the room it's in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchHit {
    pub room: String,
    pub message: ChatMessage,
    /// A thread it's in that isn't listed, as Discord sent it with the
    /// results: its name, and its channel's room id.
    pub thread: Option<(String, Option<String>)>,
}

/// A room's unread messages, as the inbox's Unreads tab shows them: the
/// oldest first, and whether more came after them than it shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnreadPage {
    pub messages: Vec<ChatMessage>,
    pub more: bool,
}

/// What a request for this account's recent mentions asks Discord for, as
/// its Mentions inbox's filter menu sets it: whether @everyone and @here
/// mentions count (`everyone`), whether role mentions do (`roles`), and
/// with a server's id, only that server's (`guild_id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MentionsQuery {
    pub everyone: bool,
    pub roles: bool,
    pub server: Option<String>,
}

impl Default for MentionsQuery {
    /// As Discord's client asks before its filter changes: every kind,
    /// from every server.
    fn default() -> Self {
        Self {
            everyone: true,
            roles: true,
            server: None,
        }
    }
}

impl MentionsQuery {
    /// Whether it may list a mention `before` didn't: a kind turned back on,
    /// or a server's limit lifted or moved.
    pub fn widens(&self, before: &MentionsQuery) -> bool {
        (self.everyone && !before.everyone)
            || (self.roles && !before.roles)
            || (before.server.is_some() && self.server != before.server)
    }
}

/// The order a search's results come in, as its Sort menu offers them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchSort {
    #[default]
    Newest,
    Oldest,
    Relevant,
}

/// What a search came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Searched {
    /// A page of the messages found, and how many in all, which may grow
    /// while Discord is still `indexing_older` messages; `words` are what
    /// Discord was asked to find, without the filters.
    Page {
        total: u32,
        hits: Vec<SearchHit>,
        words: String,
        indexing_older: bool,
    },
    /// Discord is indexing what's searched: it'll be asked `again`, or it
    /// was asked as often as its client asks.
    Indexing { again: bool },
}

/// A Discord channel's topic, as its header shows it: Markdown with
/// mentions by name, as a message's body is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Topic {
    pub body: String,
    pub mentions: Vec<icebreak_text::mention::Mentioned>,
    /// Where the body shows mentions, emoji and times in place of tags.
    pub marks: Vec<icebreak_text::rich::Mark>,
    pub emoji: Vec<CustomEmoji>,
}

/// The size custom emoji pictures are downloaded at: enough for text's emoji on
/// a doubled display, and for a message of nothing but emoji.
pub const EMOJI_PICTURE_SIZE: u32 = 64;

/// The most emoji an account keeps among its favourites, as Discord's
/// client allows.
pub const MOST_FAVORITE_EMOJIS: usize = 250;

/// A server's custom emoji that this account may use where it's writing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiSet {
    /// The server, by its server id.
    pub id: String,
    pub server: String,
    /// The address of the server's icon; see [`ChatServer::icon`].
    pub icon: Option<String>,
    pub emoji: Vec<CustomEmoji>,
}

/// `text` with each `:name:` of a usable custom emoji, outside code, in Discord's
/// form, `<:name:id>`. The first emoji of a name wins.
pub fn wire_emoji(text: &str, usable: &[CustomEmoji]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut code = false;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        if next == '`' {
            code = !code;
        }
        if !code
            && next == ':'
            && !out.ends_with('<')
            && !out.ends_with("<a")
            && let Some(end) = rest[1..].find(':')
            && let name = &rest[1..1 + end]
            && name.len() >= 2
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && let Some(emoji) = usable
                .iter()
                .find(|emoji| emoji.text[1..emoji.text.len() - 1] == *name)
        {
            let animated = if emoji.animated { "a" } else { "" };
            let _ = write!(out, "<{animated}:{name}:{}>", emoji.id);
            rest = &rest[end + 2..];
            continue;
        }
        out.push(next);
        rest = &rest[next.len_utf8()..];
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reaction {
    pub key: String,
    pub count: usize,
    pub mine: bool,
}

/// Someone who reacted to a message, as a list of them shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reactor {
    /// Their user id.
    pub id: String,
    /// Their name where the message is.
    pub name: String,
    /// Their username, or Matrix id; empty when it's their name.
    pub username: String,
    /// Their avatar's address; empty for none.
    pub avatar: String,
    /// It's this account.
    pub me: bool,
}
