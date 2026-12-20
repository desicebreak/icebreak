//! Authorizing a Discord application from a clicked authorization
//! (the behaviour is in the account area; this file holds the types)

use super::*;
use crate::chat::OAuthPreview;

/// The authorization dialog, while it's open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OAuthDialog {
    /// The query of the link that opened it, which authorizing replays.
    pub query: Option<String>,
    /// What the authorization shows, once Discord answered.
    pub preview: Option<OAuthPreview>,
    /// The server picked for a server install, by its Discord id.
    pub guild: Option<String>,
    pub resolving: bool,
    pub authorizing: bool,
    /// Authorized, with nowhere else for Discord to send the person, or
    /// with an address Icebreak doesn't open.
    pub done: bool,
    /// Where Discord sends the person next, when that isn't a web page,
    /// such as an app's own `myapp://` address: Icebreak shows it to copy
    /// and never opens it, as it opens no such link in a message.
    pub next: Option<String>,
    pub error: Option<String>,
}
