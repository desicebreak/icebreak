//! What a network says of apps: interactions, commands, connected apps and
//! authorizations.

use super::*;

/// What a network says of apps and their commands, in answer to an
/// [`AppsCommand`] or as they change.
pub enum AppsEvent {
    /// A bot answered an interaction with a form, as Discord sent it, with
    /// the interaction's `nonce`.
    InteractionModal(serde_json::Value),
    /// Discord or the bot refused the interaction with this nonce, and why,
    /// in words to show.
    InteractionFailed { nonce: String, reason: String },
    /// The bot answered the interaction with this nonce.
    InteractionSucceeded(String),
    /// Discord took the interaction with this nonce but said nothing more of
    /// it in time, as across a reconnect.
    InteractionSettled(String),
    /// Discord passed the interaction with this nonce to its app, which gave
    /// it `id`: the answer's message names it in `interaction_metadata`
    /// ([`ChatMessage::interaction`]), which ends a command's "Sending
    /// command…" row.
    InteractionCreated { nonce: String, id: String },
    /// The commands of `room`'s indexes, its server's or DM's merged with
    /// the account's own, or why they couldn't be fetched. Which of them
    /// the person may use there is `Application::slash_commands`'s to say.
    CommandIndex {
        room: String,
        index: Result<Arc<CommandIndex>, String>,
    },
    /// A server's command index is out of date, and those of the DMs with
    /// its bots, or with none every index: the next use asks again.
    CommandIndexChanged { guild: Option<String> },
    /// An app's choices for the option being typed, for the autocomplete
    /// with this nonce, the newest, as Discord sent them: `{name, value}`
    /// each.
    AutocompleteChoices {
        nonce: String,
        choices: serde_json::Value,
    },
    /// What [`AppsCommand::LoadConnectedApps`] found, or why not.
    ConnectedAppsLoaded(Result<ConnectedApps, String>),
    /// The linked account `kind`/`id` as Discord now has it, none once
    /// unlinked, or why it didn't change.
    LinkedAccountChanged {
        kind: String,
        id: String,
        result: Result<Option<LinkedAccount>, String>,
    },
    /// Where to sign in to link an account of `kind`, or why not.
    LinkAccountAt {
        kind: String,
        result: Result<String, String>,
    },
    /// Whether the app authorization `id` was taken back.
    Deauthorized {
        id: String,
        result: Result<(), String>,
    },
    /// What the authorization [`AppsCommand::ResolveOAuth`] looked
    /// up by its link's query shows, or why Discord showed nothing.
    OAuthResolved {
        query: String,
        result: Result<OAuthPreview, String>,
    },
    /// The address [`AppsCommand::AuthorizeOAuth`] sends the person
    /// to next, for the link with this query, or why it didn't.
    OAuthAuthorized {
        query: String,
        result: Result<String, String>,
    },
}
