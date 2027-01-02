use super::*;

/// What fell short of a forward to one conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ForwardFailure {
    /// The message wasn't forwarded there, and why.
    Forward(String),
    /// It was, but the message added to it wasn't sent, and why.
    Note(String),
}

/// A Discord account linked on this device, as the account switcher lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscordAccount {
    /// Discord's id for the account, or an id of Icebreak's own for a login
    /// that hasn't said whose it is yet.
    pub id: String,
    /// The account's username, which is empty until it has connected once.
    pub username: String,
    /// The name it shows, which is the username when it has none.
    pub name: String,
    /// The address of its picture, if it has one; see [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
}

impl DiscordAccount {
    /// What the switcher calls the account: its username, as Discord lists
    /// accounts, else its name. An account that hasn't said either yet is
    /// shown by its user id, and as "Account" when it hasn't even one, so a
    /// row is never blank.
    pub fn label(&self) -> &str {
        [self.username.as_str(), self.name.as_str()]
            .into_iter()
            .find(|label| !label.is_empty())
            .or_else(|| {
                Some(self.id.as_str())
                    .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
            })
            .unwrap_or("Account")
    }
}

/// A new message that should notify the person, by their notification settings on its
/// network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    /// The conversation it came in.
    pub room: String,
    pub author: String,
    /// Its author's id and the message's, as the timeline names it, for the
    /// plugins that gate notifications; empty where the network gives none.
    pub author_id: String,
    pub message: String,
    /// The message as plain text.
    pub body: String,
    /// The address of the author's picture; see [`MediaCommand::Pictures`].
    pub avatar: Option<String>,
    /// It mentions this account, rather than notifying as any message there does.
    pub mention: bool,
    /// Sent @silent, which Discord's client tells of without a sound.
    pub silent: bool,
    /// The author of the message it replies to, by id and by name, for the
    /// plugins that gate notifications; empty for no reply.
    pub reply_author_id: String,
    pub reply_author: String,
}

/// A notification ready to show: its conversation, a title naming who wrote where, the
/// message, and the author's picture when Icebreak has it.
#[derive(Clone, Debug)]
pub struct Alert {
    pub room: String,
    pub title: String,
    pub body: String,
    pub picture: Option<Arc<Picture>>,
    /// A call ringing this account, rather than a message.
    pub call: bool,
    /// Who wrote it and where, for a system that shows a conversation rather
    /// than a line; none for what isn't a message.
    pub from: Option<AlertFrom>,
    /// A message mentioning this account.
    pub mention: bool,
    /// It shows without its sound, as a plugin gating it asked.
    pub quiet: bool,
    /// Its sound at this share of its loudness, in percent, as a plugin
    /// gating it asked; none plays it as loud as the settings say.
    pub volume: Option<u8>,
    /// The plugin that sent it with `notify.send`, which a click on it may
    /// be for.
    pub plugin: Option<PluginAlert>,
}

/// A message's author and its conversation, apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertFrom {
    pub author: String,
    /// The conversation's name; none for a direct message, which is its
    /// author's.
    pub place: Option<String>,
}

/// A plugin's own notification: which plugin, and what a click on it does
/// when the plugin asked for one with a room or an id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginAlert {
    pub plugin: String,
    /// The click hands the plugin a `clicked` input with `id`, and opens
    /// `room` when it names one.
    pub click: bool,
    pub id: String,
    pub room: Option<String>,
    /// Its buttons, by id and words, as the system draws them; a press hands
    /// the plugin `clicked` with the button's id.
    pub buttons: Vec<(String, String)>,
    /// It is Icebreak's own notification about a message, carrying a gating
    /// plugin's buttons (`notification_pre_show`): a click on it opens its
    /// room as Icebreak's own does, and only a button's press is the plugin's.
    pub own: bool,
}
