//! What the UI asks of an account: signing in, switching and out, trust and
//! sync, status, its own profile, two-factor codes and gifts.

use super::*;

/// What the UI asks of the account signed in.
#[derive(Clone)]
pub enum AccountCommand {
    Recover(String),
    RefreshTrust,
    RetrySync,
    /// Signs the account on this network out; the other networks' run on.
    Logout(Network),
    /// Add an account with these answers to its network's sign-in, beside
    /// any already signed in; [`AccountEvent::SignIn`] says how it goes.
    /// Discord's becomes the active account once linked, and connects in
    /// place of the one running; [`AccountEvent::Accounts`] follows.
    SignIn(crate::backend::SignInAnswers),
    /// Stop the sign-in under way on this network.
    CancelSignIn(Network),
    /// Retry a disconnected gateway without resetting its limits.
    Reconnect,
    /// List the channels hidden from the account, locked, or not, as the
    /// preference says: sent as the app starts and as it changes.
    ShowHiddenChannels(bool),
    /// Make the linked Discord account with this id the active one and
    /// connect it in place of the one running; [`AccountEvent::Switched`]
    /// and [`AccountEvent::Accounts`] follow, or [`Event::Error`] when it
    /// can't.
    SwitchAccount(Network, String),
    /// Forget the linked Discord account with this id on this device, ending
    /// its session on Discord if Icebreak's QR login made it.
    /// [`AccountEvent::Accounts`] follows; so does [`AccountEvent::Switched`]
    /// when it was the active one and another takes its place, or
    /// [`AccountEvent::Unlinked`] when it was the last, then
    /// [`AccountEvent::SessionKept`] for a pasted token.
    RemoveAccount(Network, String),
    /// Forget every linked Discord account on this device, ending the
    /// running one's session on Discord if Icebreak's QR login made it;
    /// [`AccountEvent::Unlinked`] follows, then [`AccountEvent::SessionKept`]
    /// for a pasted token.
    Unlink,
    /// Set the Discord custom status, or clear it with `None`;
    /// [`AccountEvent::CustomStatusSet`] follows.
    SetCustomStatus(Option<CustomStatus>),
    /// Set the Discord status: `online`, `idle`, `dnd` or `invisible`;
    /// [`AccountEvent::StatusSet`] follows.
    SetStatus(AccountPresence),
    /// Share the game the Discord account plays, or stop;
    /// [`AccountEvent::ShowGameSet`] follows.
    ShowGame(bool),
    /// Nobody has used Icebreak since then, in Unix milliseconds, or someone is
    /// using it again; Discord goes AFK, and idle if `show_idle`, as its web
    /// client does, after `idle_after_ms` when a plugin set one
    /// (`presence.idle_options`; 0 never shows idle).
    Inactive {
        since: Option<u64>,
        show_idle: bool,
        idle_after_ms: Option<u64>,
    },
    /// This account's profile for its editor: in a Discord server, by its
    /// server id, or its main profile; [`AccountEvent::OwnProfile`] follows.
    OwnProfile {
        server: Option<String>,
    },
    /// Read the picture at `path` for a profile, as Discord takes it, with
    /// a preview; [`AccountEvent::ProfilePicture`] follows.
    ProfilePicture {
        kind: ProfilePicture,
        path: PathBuf,
    },
    /// Change this account's profile in a Discord server, by its server
    /// id, or its main profile; [`AccountEvent::ProfileSaved`] follows.
    SaveProfile {
        server: Option<String>,
        change: Box<ProfileChange>,
    },
    /// Change this account's Discord username with its current password;
    /// [`AccountEvent::UsernameChanged`] follows.
    ChangeUsername {
        username: String,
        password: String,
    },
    /// Confirm a request Discord held back for two-factor authentication,
    /// by its prompt's id, with a code, password or backup code;
    /// [`AccountEvent::MfaFinished`] follows, and the request goes again.
    FinishMfa {
        id: u64,
        method: MfaMethod,
        code: String,
    },
    /// Have Discord text a code for a prompt; [`AccountEvent::MfaTexted`] follows.
    TextMfa(u64),
    /// Give up on a prompt; the request waiting on it fails.
    CancelMfa(u64),
    /// Look up a Discord gift by its code, before offering to redeem
    /// it. [`AccountEvent::GiftResolved`] follows.
    ResolveGift {
        code: String,
    },
    /// Redeem the Discord gift with this code for this account, in the
    /// room `room` names when its link was opened in one.
    /// [`AccountEvent::GiftRedeemed`] follows.
    RedeemGift {
        code: String,
        room: Option<String>,
    },
}

impl AccountCommand {
    /// Which network carries it out: Matrix's trust, sync and sign-out (a
    /// build without Matrix unlinks Discord instead), and Discord's for the
    /// rest.
    pub(super) fn route(&self) -> Route {
        match self {
            Self::Logout(network)
            | Self::CancelSignIn(network)
            | Self::SwitchAccount(network, _)
            | Self::RemoveAccount(network, _) => Route::of_network(*network),
            Self::SignIn(answers) => Route::of_network(answers.network),
            Self::Recover(_) | Self::RefreshTrust => Route::Matrix,
            // Whichever is offline tries again.
            Self::RetrySync => Route::Every,
            _ => Route::Discord,
        }
    }
}
