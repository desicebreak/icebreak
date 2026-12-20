//! Joining a Discord server by an invite: Join a Server, from the "+" at the
//! (the behaviour is in the account area; this file holds the types)

use icebreak_model::chat::InvitePreview;
use icebreak_protocol::chat::PickedPicture;

/// Maximum length of a Discord server name, in characters.
pub const SERVER_NAME_LIMIT: usize = 100;

/// The Create a Server dialog, while open.
#[derive(Clone, Debug, Default)]
pub struct CreateServerDialog {
    pub name: String,
    pub icon: Option<PickedPicture>,
    pub reading_icon: bool,
    pub creating: bool,
    pub error: Option<String>,
}

/// An invite linked in a message, for its card under the message. Kept for
/// the session, as Discord's client keeps the invites it looked up: a list
/// that let go of some would look them up again with each new message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InlineInvite {
    Loading,
    Valid(InvitePreview),
    Invalid,
    /// To a friend or a group DM, which get no card here.
    NotAServer,
}

/// The Join a Server dialog, while it's open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JoinDialog {
    /// The code of the invite looked up or shown.
    pub code: Option<String>,
    /// What the invite shows, once Discord answered.
    pub preview: Option<InvitePreview>,
    /// This account is in the server already, so the dialog opens it.
    pub member: bool,
    /// A clicked invite link opened the dialog, which then has no field.
    pub from_link: bool,
    pub resolving: bool,
    pub joining: bool,
    /// The page with the captcha Discord asked for before joining.
    pub captcha: Option<String>,
    pub error: Option<String>,
}
