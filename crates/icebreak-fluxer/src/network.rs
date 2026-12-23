//! The Fluxer adapter. One account at a time, its login saved on this device.
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    error::Secret,
    id::{FluxerAccountId, RoomId},
    instance,
    model::{Attachment, Id},
    service::Account,
    transport::Http,
};
use icebreak_model::{
    chat::Picture,
    network::{FLUXER, Network, NetworkInfo},
    secrets,
};
use icebreak_protocol::{
    backend::{
        Factor, FieldKind, SavedAccount, Session, SessionContext, SignInChallenge, SignInField,
        SignInFlow, SignInProgress, SignInStep, Which,
    },
    chat::{AccountCommand, AccountEvent, AccountView, Command, Event},
};
use icebreak_text::i18n::later;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

mod pictures;
mod retry;
mod room;
mod saved;
mod sign_in;
mod views;

use pictures::Downloads;
use retry::Retry;
use sign_in::{Outcome, Ready};

/// Registers Fluxer with the application.
pub struct FluxerNetwork;

static FLOW: SignInFlow = SignInFlow {
    intro: later("Sign in to your Fluxer instance."),
    warning: None,
    kept: None,
    beside: true,
    steps: &[SignInStep::Form {
        fields: &[
            SignInField {
                key: "instance",
                label: later("Instance"),
                kind: FieldKind::Url,
                placeholder: "",
                initial: instance::OFFICIAL_ORIGIN,
            },
            SignInField {
                key: "identity",
                label: later("Email or username"),
                kind: FieldKind::Login,
                placeholder: "",
                initial: "",
            },
            SignInField {
                key: "password",
                label: later("Password"),
                kind: FieldKind::Password,
                placeholder: "",
                initial: "",
            },
        ],
        submit: later("Sign in"),
        note: Some(later("Icebreak stays signed in until you sign out.")),
        link: None,
    }],
};

impl icebreak_protocol::backend::Network for FluxerNetwork {
    fn info(&self) -> &'static NetworkInfo {
        &FLUXER
    }
    fn saved(&self, root: &Path) -> Vec<SavedAccount> {
        if !saved::present(root) {
            return Vec::new();
        }
        vec![SavedAccount {
            id: String::new(),
            name: String::new(),
            active: true,
        }]
    }
    fn sign_in(&self) -> &'static SignInFlow {
        &FLOW
    }
    fn start(&self, context: SessionContext, which: Which) -> anyhow::Result<Session> {
        let (commands, receiver) = mpsc::unbounded_channel();
        let task = context
            .runtime
            .spawn(run(context.root, which, receiver, context.events));
        Ok(Session { commands, task })
    }
}

struct Login {
    account: Account,
    http: Http,
    id: FluxerAccountId,
    record: saved::Record,
    user: String,
    timeline: Vec<Arc<icebreak_model::chat::ChatMessage>>,
    opened: Option<String>,
    /// The files of the open room's messages, by message.
    files: HashMap<String, Vec<Attachment>>,
    /// The messages of the open room that are on screen.
    visible: HashSet<String>,
    /// Their pictures, by file; none while one is on its way.
    pictures: HashMap<String, Option<Arc<Picture>>>,
    /// How the instance names each custom emoji shown, by what a row shows.
    emoji: HashMap<String, String>,
}

/// The notice saying where the login is kept.
fn kept(view: &mut AccountView, saved: bool) {
    if let Some(signed_in) = &mut view.signed_in {
        signed_in.storage = if saved {
            secrets::notice()
        } else {
            later("Memory only")
        };
    }
}

/// Saves a new sign-in's token where the next start finds it, off the
/// session's thread: a credential store can take a moment.
async fn save(root: PathBuf, login: &Login, token: Secret) -> anyhow::Result<()> {
    let record = login.record.clone();
    tokio::task::spawn_blocking(move || saved::save(saved::store(), &root, &record, &token)).await?
}

async fn run(
    root: PathBuf,
    which: Which,
    mut commands: UnboundedReceiver<Command>,
    events: UnboundedSender<Event>,
) {
    let account = |event| Event::Account(Network::Fluxer, event);
    let mut current: Option<Login> = None;
    let mut waiting = None;
    // Whether what is pending is a sign-in the person asked for, whose
    // failure its screen shows.
    let mut asked = matches!(which, Which::SignIn(_));
    let mut pending = Some(match which {
        Which::Saved => sign_in::restore(root.clone()),
        Which::SignIn(answers) => sign_in::attempt(answers, None),
    });
    let (fetched, mut pictures) = mpsc::unbounded_channel();
    let downloads = Downloads::new(fetched);
    // A saved login whose instance can't be reached stays shown, and is
    // tried again.
    let mut retry = Retry::new();
    let mut unreached = false;
    loop {
        let command = tokio::select! {
            biased;
            next = commands.recv() => match next {
                Some(command) => command,
                None => break,
            },
            () = retry.due(), if pending.is_none() && waiting.is_none() => {
                asked = false;
                pending = Some(sign_in::restore(root.clone()));
                continue;
            },
            result = async { pending.as_mut().expect("pending sign-in").await }, if pending.is_some() => {
                pending = None;
                match result.map_err(anyhow::Error::from).and_then(|result| result) {
                    Ok(Outcome::NotSaved) => retry.stop(),
                    Ok(Outcome::Unreachable(record, reason)) => {
                        retry.failed();
                        if !std::mem::replace(&mut unreached, true) {
                            let view = views::unreachable(&record, reason);
                            let _ = events.send(account(AccountEvent::View(Arc::new(view))));
                            let _ = events.send(account(AccountEvent::Sync(false)));
                        }
                    }
                    Ok(Outcome::Waiting(challenge, error)) => {
                        waiting = Some(challenge);
                        let challenge = SignInChallenge {
                            factor: Factor::Authenticator,
                            others: Vec::new(),
                            passkey: false,
                            error,
                        };
                        let _ = events.send(account(AccountEvent::SignIn(SignInProgress::Challenge(challenge))));
                    }
                    Ok(Outcome::Ready(ready)) => {
                        let Ready { login, mut view, token } = *ready;
                        let signed_in = token.is_some();
                        let mut unsaved = None;
                        if let Some(token) = token {
                            unsaved = save(root.clone(), &login, token).await.err();
                        }
                        kept(&mut view, unsaved.is_none());
                        retry.stop();
                        unreached = false;
                        if let Some(mut old) = current.replace(login) {
                            let _ = old.account.logout(&old.http);
                        }
                        if signed_in {
                            let _ = events.send(account(AccountEvent::SignIn(SignInProgress::Done)));
                        }
                        let _ = events.send(account(AccountEvent::View(Arc::new(view))));
                        // Connected, which the window's account card says.
                        let _ = events.send(account(AccountEvent::Sync(true)));
                        if let Some(error) = unsaved {
                            let _ = events.send(Event::Error(error.to_string()));
                        }
                    }
                    Err(error) if asked => {
                        let _ = events.send(account(AccountEvent::SignIn(SignInProgress::Failed(
                            error.to_string(),
                        ))));
                    }
                    Err(error) => {
                        retry.stop();
                        let _ = events.send(Event::Error(error.to_string()));
                        // The account shown has no login any more.
                        if std::mem::take(&mut unreached) {
                            let _ = events.send(account(AccountEvent::LoggedOut));
                        }
                    }
                }
                continue;
            },
            Some((room, id, picture)) = pictures.recv() => {
                if let Some(login) = &mut current
                    && login.opened.as_ref() == Some(&room)
                    && let Some(held) = login.pictures.get_mut(&id)
                {
                    *held = picture;
                    if login.show_pictures() {
                        login.publish(&room, &events);
                    }
                }
                continue;
            }
        };
        match command {
            Command::Account(AccountCommand::SignIn(answers))
                if answers.network == Network::Fluxer =>
            {
                asked = true;
                pending = Some(sign_in::attempt(answers, waiting.take()));
            }
            Command::Account(AccountCommand::CancelSignIn(Network::Fluxer)) => {
                pending = None;
                waiting = None;
            }
            // Reconnect, without waiting for the next try.
            Command::Account(AccountCommand::RetrySync) if unreached && pending.is_none() => {
                retry.stop();
                asked = false;
                pending = Some(sign_in::restore(root.clone()));
            }
            Command::Account(AccountCommand::Logout(Network::Fluxer)) => {
                waiting = None;
                pending = None;
                retry.stop();
                unreached = false;
                let mut failed = None;
                if let Some(mut login) = current.take() {
                    failed = login
                        .account
                        .logout(&login.http)
                        .err()
                        .map(|why| why.to_string());
                }
                let dir = root.clone();
                let forgot =
                    tokio::task::spawn_blocking(move || saved::forget(saved::store(), &dir)).await;
                if let Ok(Err(why)) = forgot {
                    failed = Some(why.to_string());
                }
                if let Some(failed) = failed {
                    let _ = events.send(Event::Error(failed));
                }
                let _ = events.send(account(AccountEvent::LoggedOut));
            }
            Command::Room(room) => {
                if let Some(login) = &mut current {
                    login.command(room, &events, &downloads);
                }
            }
            Command::Media(command) => {
                if let Some(login) = &mut current {
                    login.media(command, &events);
                }
            }
            _ => {}
        }
    }
}

impl Login {
    fn new(account: Account, http: Http, id: FluxerAccountId, record: saved::Record) -> Self {
        Self {
            account,
            http,
            id,
            user: record.user.clone(),
            record,
            timeline: Vec::new(),
            opened: None,
            files: HashMap::new(),
            visible: HashSet::new(),
            pictures: HashMap::new(),
            emoji: HashMap::new(),
        }
    }

    fn channel(&self, room: &str) -> Option<Id> {
        let parsed = RoomId::parse(room).ok()?;
        (parsed.account() == self.id).then(|| Id::new(parsed.channel().as_str()))
    }
}
