//! What the UI asks of apps: interactions, slash commands, ephemeral
//! messages, OAuth and the connected apps.

use super::*;

/// What the UI asks of apps and the accounts connected to this one.
#[derive(Clone)]
pub enum AppsCommand {
    /// Uses a bot's button or select menu, or submits the form it opened,
    /// as the person just did. [`AppsEvent::InteractionSucceeded`],
    /// [`AppsEvent::InteractionFailed`], [`AppsEvent::InteractionModal`] or, with no
    /// word from Discord, [`AppsEvent::InteractionSettled`] follows, by its nonce.
    /// See `discord_text/interactions.rs`.
    Interact(Box<Interaction>),
    /// The commands of `room`: its server's command index, or its DM's,
    /// with the user-installed apps'. Sent only once the person types `/`,
    /// never ahead; the service keeps each index until Discord says it
    /// changed. [`AppsEvent::CommandIndex`] follows. See
    /// `discord_text/app_commands.rs`.
    CommandIndex { room: String },
    /// Runs an app's command in `room`, as typed or chosen from a menu.
    /// [`AppsEvent::InteractionCreated`] follows once Discord passed it to the
    /// app, then [`AppsEvent::InteractionSucceeded`],
    /// [`AppsEvent::InteractionFailed`], [`AppsEvent::InteractionModal`] or
    /// [`AppsEvent::InteractionSettled`], by its nonce. See
    /// `discord_text/interactions.rs`.
    RunCommand(Box<CommandRun>),
    /// Asks an app for its choices for the option being typed, on a
    /// keystroke in it, once typing pauses for 300 ms.
    /// [`AppsEvent::AutocompleteChoices`] follows for the newest alone; an
    /// older one, or one the app didn't answer, gets nothing.
    Autocomplete(Box<CommandRun>),
    /// Hides the ephemeral message `item` in `room`, as Discord's "Dismiss
    /// message" does: only here, with no request, for good.
    DismissEphemeral { room: String, item: String },
    /// Look up what authorizing a Discord application from the link
    /// whose query this is would do. [`AppsEvent::OAuthResolved`] follows.
    ResolveOAuth { query: String },
    /// Authorize the application the link whose query this is names,
    /// in the server by its Discord id when it installs to one.
    /// [`AppsEvent::OAuthAuthorized`] follows.
    AuthorizeOAuth {
        query: String,
        guild: Option<String>,
    },
    /// List the accounts linked to the Discord account and the apps it
    /// authorized; [`AppsEvent::ConnectedAppsLoaded`] follows.
    LoadConnectedApps,
    /// Show a linked account on the profile or not, or what it does as the
    /// status or not; [`AppsEvent::LinkedAccountChanged`] follows.
    SetLinkedAccount {
        kind: String,
        id: String,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    },
    /// Unlink an account; [`AppsEvent::LinkedAccountChanged`] follows.
    RemoveLinkedAccount { kind: String, id: String },
    /// Ask where to sign in to link an account of `kind`;
    /// [`AppsEvent::LinkAccountAt`] follows.
    LinkAccount { kind: String },
    /// Take back an app's authorization, by its id; [`AppsEvent::Deauthorized`]
    /// follows.
    Deauthorize { id: String },
}
