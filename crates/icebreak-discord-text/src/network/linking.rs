//! Adding a Discord account: the [`SignInFlow`] the window draws, and the
//! login the session runs for it, by password (`password`), QR code or a
//! pasted token. The login goes into the OS credential store beside the
//! accounts already linked, and becomes the active one; see
//! `icebreak_discord_api::password_login`, `remote_auth` and `token`.

use icebreak_discord_api::{
    api::{Api, Refused},
    password_login::{Reply, Zeroizing},
    remote_auth::{self, Step, Stopped},
    token,
};
use icebreak_model::network::Network;
use icebreak_protocol::{
    backend::{
        FieldKind, IN_FILE, SignInAnswers, SignInField, SignInFlow, SignInLink, SignInProgress,
        SignInStep,
    },
    chat::{AccountEvent, Event},
};
use icebreak_text::i18n::later;
use tokio::{
    sync::mpsc::{self, UnboundedSender},
    task::JoinHandle,
};

use super::password;

/// Discord's sign-in: a password, a QR code the phone app scans, or a
/// pasted token.
pub(super) static SIGN_IN: SignInFlow = SignInFlow {
    intro: later("Link your Discord account to Icebreak."),
    warning: Some(later(
        "Discord doesn't allow apps like Icebreak on personal accounts. Linking puts your account at some risk of being suspended.",
    )),
    kept: Some(later(
        "Icebreak forgot your login on this device. If you pasted a token, the app or browser you copied it from is still signed in.",
    )),
    beside: true,
    steps: &[
        SignInStep::Form {
            fields: &[
                SignInField {
                    key: "account",
                    label: later("EMAIL OR PHONE NUMBER"),
                    kind: FieldKind::Login,
                    placeholder: later("you@example.com or +15551234567"),
                    initial: "",
                },
                SignInField {
                    key: "password",
                    label: later("PASSWORD"),
                    kind: FieldKind::Password,
                    placeholder: "",
                    initial: "",
                },
            ],
            submit: later("Sign in"),
            note: Some(later(
                "Discord may treat a password sign-in from another app as suspicious and ask you to confirm by email or reset your password.",
            )),
            link: Some(SignInLink {
                label: later("Forgot your password?"),
                url: "https://discord.com/login",
            }),
        },
        SignInStep::Qr {
            lead: Some(later("Link your Discord account with your phone.")),
            start: later("Show the code"),
            again: later("Try again"),
            title: later("Scan it with the Discord app"),
            hint: later(
                "On your phone, open Discord, go to Settings, tap Scan QR Code, and point the camera here. A new code replaces this one after a couple of minutes.",
            ),
            confirm: later("Linking {}. Tap Log in on your phone to finish."),
            note: Some(later(
                "Pasting a token from another app can make Discord sign that app out. The QR code is the safe way to link.",
            )),
        },
        SignInStep::PasteToken {
            key: "token",
            open: later("Use a token"),
            label: later("Discord token"),
            submit: later("Link"),
            help: later(
                "Anyone with your token can use your account. Paste it only here, and never share it.",
            ),
        },
    ],
};

/// How a login ended, for the session.
pub(super) enum Linked {
    /// Saved, and the active account now.
    Done,
    /// A code showed and expired before anyone confirmed it: a new one
    /// replaces it.
    Expired,
    /// It failed, as its progress said.
    Ended,
}

/// Where the Discord login is kept, as the settings say it. The interface
/// translates it where it shows it (`tr` there), since it is sent once.
pub fn login_storage() -> &'static str {
    if token::kept_in_file() {
        later(
            "The Discord token is stored in a file on this computer that only your user can read.",
        )
    } else {
        // A phone's store has its own name, as every network's line says it.
        if cfg!(any(target_os = "android", target_os = "ios")) {
            icebreak_model::secrets::notice()
        } else {
            later("The Discord token is stored in the OS credential store.")
        }
    }
}

/// A login under way.
pub(super) struct Attempt {
    pub(super) task: JoinHandle<Linked>,
    /// Where a password sign-in takes what the person does with its
    /// challenges.
    pub(super) replies: Option<UnboundedSender<Reply>>,
    /// What to start again with once a QR code expires. A password or a
    /// token isn't kept.
    pub(super) again: Option<SignInAnswers>,
}

/// Starts a login with these answers on the session's runtime: by the
/// password or the pasted token among them, or by QR code. Its progress goes
/// to `events`; dropping the handle doesn't stop it, aborting it does.
pub(super) fn start(answers: &SignInAnswers, events: &UnboundedSender<Event>) -> Attempt {
    if answers.has(IN_FILE)
        && let Err(error) = token::keep_in_file()
    {
        tracing::warn!(
            error = format!("{error:#}"),
            "could not keep the Discord login in a file"
        );
    }
    let events = events.clone();
    let report = move |step| {
        let _ = events.send(Event::Account(Network::Discord, AccountEvent::SignIn(step)));
    };
    let (mut replies, mut again) = (None, None);
    let task = if !answers.get("password").is_empty() {
        let (sender, receiver) = mpsc::unbounded_channel();
        replies = Some(sender);
        tokio::spawn(password::sign_in(
            answers.get("account").to_owned(),
            Zeroizing::new(answers.get("password").to_owned()),
            receiver,
            report,
        ))
    } else if !answers.get("token").trim().is_empty() {
        tokio::spawn(with_token(answers.get("token").to_owned(), report))
    } else {
        again = Some(answers.clone());
        tokio::spawn(by_code(report))
    };
    Attempt {
        task,
        replies,
        again,
    }
}

/// Why the login couldn't be kept, or the link made. A locked keyring says
/// what to do in its own words.
pub(super) fn failed(error: &anyhow::Error) -> SignInProgress {
    match error.downcast_ref::<token::KeyringTrouble>() {
        Some(token::KeyringTrouble::Missing) => SignInProgress::NoKeyring,
        Some(locked) => SignInProgress::Failed(locked.to_string()),
        None => SignInProgress::Failed(format!("Icebreak couldn't link Discord: {error}")),
    }
}

/// Links the account a pasted token belongs to, once Discord accepts it.
async fn with_token(token: String, progress: impl Fn(SignInProgress)) -> Linked {
    let token = match token::clean(&token) {
        Ok(token) => token,
        Err(error) => {
            progress(SignInProgress::Failed(error.to_string()));
            return Linked::Ended;
        }
    };
    let checked = async {
        token::check()?;
        let api = Api::new(token.clone())?;
        api.learn_build_number().await;
        api.me().await?;
        token::store_as(&token, token::Origin::Pasted)
    };
    match checked.await {
        Ok(()) => {
            progress(SignInProgress::Done);
            Linked::Done
        }
        Err(error) => {
            progress(match error.downcast_ref::<Refused>() {
                Some(Refused(status)) if status.as_u16() == 401 => {
                    SignInProgress::Failed("Discord didn't accept that token.".into())
                }
                _ => {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not link Discord by token"
                    );
                    failed(&error)
                }
            });
            Linked::Ended
        }
    }
}

/// Links an account by QR code, telling `progress` how it goes until it
/// ends.
async fn by_code(progress: impl Fn(SignInProgress)) -> Linked {
    // Before a code shows: one confirmed starts a session on Discord that
    // would be lost with a login that can't be kept.
    if let Err(error) = token::check() {
        tracing::warn!(error = format!("{error:#}"), "could not link Discord");
        progress(failed(&error));
        return Linked::Ended;
    }
    let shown = std::sync::atomic::AtomicBool::new(false);
    let linked = remote_auth::link(|step| {
        progress(match step {
            Step::Code(address) => {
                shown.store(true, std::sync::atomic::Ordering::Relaxed);
                SignInProgress::Code(address)
            }
            Step::Scanned { name, .. } => SignInProgress::Scanned(name),
            Step::Captcha(page) => SignInProgress::Captcha(page),
        });
    })
    .await;
    match linked.and_then(|login| token::store_as(&login, token::Origin::Qr)) {
        Ok(()) => {
            progress(SignInProgress::Done);
            Linked::Done
        }
        Err(error) => {
            match error.downcast_ref::<Stopped>() {
                // A code that showed expired, so a new one replaces it.
                // Without one, the service turned Icebreak away.
                Some(Stopped::Expired) if shown.into_inner() => return Linked::Expired,
                Some(Stopped::Expired) => progress(SignInProgress::Failed(
                    "Discord's login service closed the connection. Try again.".into(),
                )),
                Some(stopped) => progress(SignInProgress::Failed(stopped.to_string())),
                None => {
                    tracing::warn!(error = format!("{error:#}"), "could not link Discord");
                    progress(failed(&error));
                }
            }
            Linked::Ended
        }
    }
}
