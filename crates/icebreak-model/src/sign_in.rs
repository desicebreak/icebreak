//! What a sign-in asks of the person between their password and a login:
//! here, below both the networks that ask and the window that draws it.

/// What a sign-in waits on before it can finish: a code the person types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignInChallenge {
    /// Where the code comes from.
    pub factor: Factor,
    /// The other ways the person may switch to.
    pub others: Vec<Factor>,
    /// The account also takes a security key or passkey, which Icebreak
    /// can't use; the screen says so.
    pub passkey: bool,
    /// Why the last code was refused, or the last request failed.
    pub error: Option<String>,
}

/// A way to confirm a sign-in with a code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Factor {
    /// An authenticator app's code; a backup code where the network takes
    /// either in its place.
    Authenticator,
    /// One of the codes saved for when the others are lost.
    Backup,
    /// A code the network texts, to the redacted number once it was sent.
    Sms(Option<String>),
    /// A code texted to this number to allow signing in from a new place.
    Location(String),
}

impl Factor {
    /// Its name, as the window answers with it to switch to it.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Authenticator => "authenticator",
            Self::Backup => "backup",
            Self::Sms(_) => "sms",
            Self::Location(_) => "location",
        }
    }
}
