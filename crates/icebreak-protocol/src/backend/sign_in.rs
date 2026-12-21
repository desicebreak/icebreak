//! How a network adds an account, as data: the [`SignInFlow`] the window
//! draws with its own widgets, the [`SignInAnswers`] it sends back, and the
//! [`SignInProgress`] a session reports while it signs in. The texts are
//! English, marked with `later` for the window to translate as it draws.

use icebreak_model::network::Network;

/// How a network adds an account: what the screen says, and the ways in.
#[derive(Debug)]
pub struct SignInFlow {
    /// What the screen says under its title.
    pub intro: &'static str,
    /// A warning shown above the ways in, such as a risk to the account.
    pub warning: Option<&'static str>,
    /// What the screen says after a sign-out forgot the login but left the
    /// session it came from running elsewhere.
    pub kept: Option<&'static str>,
    /// The ways in, offered together.
    pub steps: &'static [SignInStep],
    /// Whether its session signs in beside other networks' accounts, as
    /// [`crate::chat::AccountCommand::SignIn`] asks; otherwise only the
    /// sign-in screen starts one.
    pub beside: bool,
}

impl SignInFlow {
    /// The kind of the field `key`, where a form asks it.
    pub fn kind(&self, key: &str) -> Option<FieldKind> {
        self.steps.iter().find_map(|step| match step {
            SignInStep::Form { fields, .. } => fields
                .iter()
                .find(|field| field.key == key)
                .map(|field| field.kind),
            _ => None,
        })
    }
}

/// One way into an account.
#[derive(Debug)]
pub enum SignInStep {
    /// Fields asked together and sent at once.
    Form {
        fields: &'static [SignInField],
        submit: &'static str,
        /// Under the form.
        note: Option<&'static str>,
    },
    /// A code another device scans. Its button sends [`QR`] as the answer;
    /// the session then reports [`SignInProgress::Code`] and
    /// [`SignInProgress::Scanned`], and makes a new code when one expires.
    Qr {
        /// The button that asks for a code, and asks again after a failure.
        start: &'static str,
        again: &'static str,
        /// Above the code, and beside it.
        title: &'static str,
        hint: &'static str,
        /// Once scanned, with `{}` for whose account it is.
        confirm: &'static str,
        /// Under the buttons.
        note: Option<&'static str>,
    },
    /// A token pasted from somewhere already signed in, behind a button
    /// that shows its field.
    PasteToken {
        key: &'static str,
        open: &'static str,
        label: &'static str,
        submit: &'static str,
        /// Under the field.
        help: &'static str,
    },
}

/// A field of a [`SignInStep::Form`].
#[derive(Debug)]
pub struct SignInField {
    /// The key its answer is sent under.
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub placeholder: &'static str,
    /// What the field holds before the person types.
    pub initial: &'static str,
}

/// What a field takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    /// Hidden as it's typed, and sent untrimmed.
    Password,
    Url,
}

/// Only this answer is sent when a session requests an authenticator code.
pub const AUTHENTICATOR: &str = "authenticator";

/// The answer a [`SignInStep::Qr`] button sends.
pub const QR: (&str, &str) = ("method", "qr");

/// The answer that keeps the login in a file only the person's user reads,
/// sent again with the others after [`SignInProgress::NoKeyring`].
pub const IN_FILE: (&str, &str) = ("storage", "file");

/// What the person gave a network's sign-in, by the keys its flow asked
/// for.
#[derive(Clone)]
pub struct SignInAnswers {
    pub network: Network,
    pub answers: Vec<(&'static str, String)>,
}

impl std::fmt::Debug for SignInAnswers {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SignInAnswers")
            .field("network", &self.network)
            .finish_non_exhaustive()
    }
}

impl SignInAnswers {
    /// The answer to the field `key`; empty if it wasn't asked.
    pub fn get(&self, key: &str) -> &str {
        self.answers
            .iter()
            .find(|(asked, _)| *asked == key)
            .map_or("", |(_, answer)| answer)
    }

    /// Whether `answer` is among them, as [`QR`] or [`IN_FILE`].
    pub fn has(&self, answer: (&str, &str)) -> bool {
        self.get(answer.0) == answer.1
    }
}

/// How a sign-in under way goes, as the session reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SignInProgress {
    /// The session holds a ticket. An optional error explains a refused code.
    Authenticator(Option<String>),
    /// The code to show, as the address it carries.
    Code(String),
    /// Someone scanned it, by their name, and confirms on their device.
    Scanned(String),
    /// The network wants a captcha solved, on the page at this address,
    /// which the window opens.
    Captcha(String),
    /// The account is signed in and its login saved; the session connects
    /// it.
    Done,
    /// No keyring is running to keep the login in: the screen offers to
    /// keep it in a file, with [`IN_FILE`].
    NoKeyring,
    Failed(String),
}
