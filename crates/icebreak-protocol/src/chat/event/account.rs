//! What a network says of the account: its state, sign-in, profile,
//! status, two-factor prompts and gifts.

use super::*;

/// What a network says of the account it's signed in to.
pub enum AccountEvent {
    /// What the account looks like now: sent as it signs in and after each
    /// change, sharing what didn't change with the view before.
    View(Arc<AccountView>),
    /// [`AccountCommand::Unlink`] forgot the account, or
    /// [`AccountCommand::RemoveAccount`] forgot the last one.
    Unlinked,
    /// The Discord accounts linked on this device, and which is active. Sent
    /// when Icebreak starts with any, and after each change to them.
    Accounts {
        accounts: Vec<DiscordAccount>,
        /// The active account's id; empty when none is linked.
        active: String,
    },
    /// The active Discord account is another now: what Icebreak showed of the
    /// one before belongs to it no longer.
    Switched,
    /// How the sign-in [`AccountCommand::SignIn`] asked for goes.
    SignIn(crate::backend::SignInProgress),
    /// The account just unlinked, or signed out of, with none left, was
    /// linked with a pasted token, or before Icebreak kept how, so its session
    /// stays signed in: a pasted token's is the app or browser it came from.
    SessionKept,
    /// Whether [`AccountCommand::SetCustomStatus`] changed it, or why not.
    CustomStatusSet(Result<(), String>),
    /// Whether [`AccountCommand::SetStatus`] changed it, or why not.
    StatusSet(Result<(), String>),
    /// Whether [`AccountCommand::ShowGame`] changed it, or why not.
    ShowGameSet(Result<(), String>),
    /// This account's profile in a Discord server, by its server id, or
    /// its main profile, as [`AccountCommand::OwnProfile`] asked, or why
    /// Discord didn't give it.
    OwnProfile {
        server: Option<String>,
        result: Result<Box<OwnProfile>, String>,
    },
    /// The picture [`AccountCommand::ProfilePicture`] read, from `path`, or
    /// why it can't be one.
    ProfilePicture {
        kind: ProfilePicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    },
    /// Whether Discord took the change to this account's profile in a
    /// server, or its main one, or why not.
    ProfileSaved {
        server: Option<String>,
        result: Result<(), String>,
    },
    /// Whether Discord accepted the new username, or why not.
    UsernameChanged(Result<String, String>),
    /// Discord holds a request back until this account confirms with
    /// two-factor authentication, by one of `methods` in Discord's order;
    /// [`AccountCommand::FinishMfa`] or [`AccountCommand::CancelMfa`]
    /// answers it by `id`.
    MfaRequired {
        id: u64,
        methods: Vec<MfaMethod>,
    },
    /// Whether Discord took a confirmation, or why not; the prompt stays
    /// open for another try when it didn't.
    MfaFinished {
        id: u64,
        result: Result<(), String>,
    },
    /// Where Discord texted a code for a prompt, or why it didn't.
    MfaTexted {
        id: u64,
        result: Result<String, String>,
    },
    /// What the gift [`AccountCommand::ResolveGift`] looked up by its
    /// code shows, or why Discord showed nothing.
    GiftResolved {
        code: String,
        result: Result<GiftPreview, String>,
    },
    /// Whether [`AccountCommand::RedeemGift`] redeemed the gift with
    /// this code, or why it didn't.
    GiftRedeemed {
        code: String,
        result: Result<(), String>,
    },
    /// Discord asked for a captcha on an API action: `Some(page)` opens the
    /// challenge in the browser, and `None` clears the waiting notice.
    Captcha(Option<String>),
    /// The network signed in, before it has a view of its own to send: the
    /// Discord-only build's start, which has no sign-in of its own.
    Connected {
        user: String,
        trusted: bool,
        storage: &'static str,
    },
    Trust {
        trusted: bool,
        error: Option<&'static str>,
    },
    Sync(bool),
    LoggedOut,
}
