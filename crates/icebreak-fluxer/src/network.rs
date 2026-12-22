//! The Fluxer adapter. An account lives for the lifetime of this session.
use std::{path::Path, sync::Arc, time::Duration};

use crate::{
    client::{Cursor, Page},
    error::Secret,
    http::{self, Bounds},
    id::{FluxerAccountId, RoomId},
    instance::{self, AddressPolicy},
    model::Id,
    service::{Account, Parts, SignIn, SignInStep as Step},
    transport::{Http, System},
};
use icebreak_model::network::{FLUXER, Network, NetworkInfo};
use icebreak_protocol::{
    backend::{
        CODE, Factor, FieldKind, SavedAccount, Session, SessionContext, SignInAnswers,
        SignInChallenge, SignInField, SignInFlow, SignInProgress, SignInStep, Which,
    },
    chat::{
        AccountCommand, AccountEvent, Command, Direction, Event, History, RoomCommand, RoomEvent,
    },
};
use icebreak_text::i18n::later;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
mod views;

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
                kind: FieldKind::Text,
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
        note: Some(later("This session lasts until you close Icebreak.")),
        link: None,
    }],
};

impl icebreak_protocol::backend::Network for FluxerNetwork {
    fn info(&self) -> &'static NetworkInfo {
        &FLUXER
    }
    fn saved(&self, _: &Path) -> Vec<SavedAccount> {
        vec![]
    }
    fn sign_in(&self) -> &'static SignInFlow {
        &FLOW
    }
    fn start(&self, context: SessionContext, which: Which) -> anyhow::Result<Session> {
        let (commands, receiver) = mpsc::unbounded_channel();
        let task = context.runtime.spawn(run(which, receiver, context.events));
        Ok(Session { commands, task })
    }
}

struct Login {
    account: Account,
    http: Http,
    id: FluxerAccountId,
    user: String,
    timeline: Vec<Arc<icebreak_model::chat::ChatMessage>>,
    opened: Option<String>,
}

struct Challenge {
    flow: SignIn,
    http: Http,
}

enum Outcome {
    Ready(Box<(Login, icebreak_protocol::chat::AccountView)>),
    Waiting(Box<Challenge>, Option<String>),
}
type ResultOfLogin = anyhow::Result<Outcome>;

fn login(answers: SignInAnswers, waiting: Option<Box<Challenge>>) -> ResultOfLogin {
    if let [(CODE, code)] = answers.answers.as_slice() {
        let Some(mut challenge) = waiting else {
            anyhow::bail!("Start sign-in again to request a new code.");
        };
        let step = challenge
            .flow
            .spend_code(Secret::new(code), &challenge.http)?;
        return finish(*challenge, step);
    }
    let origin = answers.get("instance");
    let local = std::env::var("ICEBREAK_FLUXER_TEST_SERVER").is_ok_and(|server| {
        server == origin
            && url::Url::parse(origin).is_ok_and(|url| url.host_str() == Some("127.0.0.1"))
    });
    let http = Http::new(Bounds::default())?;
    let mut flow = SignIn::start(
        origin,
        AddressPolicy { allow_local: local },
        local,
        &http,
        &System,
        &instance::Bounds::default(),
    )
    .map_err(|why| anyhow::anyhow!("{why}"))?;
    let step = flow.spend(
        Secret::new(answers.get("password")),
        answers.get("identity"),
        None,
        None,
        &http,
    )?;
    finish(Challenge { flow, http }, step)
}

fn finish(challenge: Challenge, step: Step) -> ResultOfLogin {
    let mut signed = match step {
        Step::Mfa(_) if challenge.flow.wants_code() => {
            return Ok(Outcome::Waiting(Box::new(challenge), None));
        }
        Step::Failed(reason) if challenge.flow.wants_code() => {
            return Ok(Outcome::Waiting(Box::new(challenge), Some(reason)));
        }
        Step::SignedIn(signed) => signed,
        Step::Failed(reason) => anyhow::bail!("{reason}"),
        Step::Mfa(_) => anyhow::bail!("This account requires a second factor."),
        Step::Ready { .. } => anyhow::bail!("Fluxer did not complete sign-in."),
    };
    let Challenge { mut flow, http } = challenge;
    flow.name_itself(&http, &mut signed)?;
    let id = FluxerAccountId::new();
    let account = Account::new(Parts {
        key: flow.key(id, &signed.user)?,
        discovered: flow.discovered().clone(),
        session: http::Session {
            token: signed.session.token,
            language: "en".into(),
            user_agent: format!("Icebreak/{}", env!("CARGO_PKG_VERSION")),
        },
        retry_cap: Duration::from_secs(30),
        max_messages: 100,
        max_open_rooms: 4,
        max_active_guilds: 2,
        bounds: Bounds::default(),
    });
    let mut login = Login {
        account,
        http,
        id,
        user: signed.user,
        timeline: Vec::new(),
        opened: None,
    };
    let view = login.view(signed.name).inspect_err(|_| {
        let _ = login.account.logout(&login.http);
    })?;
    Ok(Outcome::Ready(Box::new((login, view))))
}

/// Dropping the receiver cancels publication even if discovery or login is
/// still waiting on HTTP. Revoke a session the window no longer wants.
fn attempt(
    answers: SignInAnswers,
    waiting: Option<Box<Challenge>>,
) -> tokio::sync::oneshot::Receiver<ResultOfLogin> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    tokio::task::spawn_blocking(move || {
        if let Err(Ok(Outcome::Ready(ready))) = sender.send(login(answers, waiting)) {
            let (mut login, _) = *ready;
            let _ = login.account.logout(&login.http);
        }
    });
    receiver
}

async fn run(
    which: Which,
    mut commands: UnboundedReceiver<Command>,
    events: UnboundedSender<Event>,
) {
    let account = |event| Event::Account(Network::Fluxer, event);
    let mut current: Option<Login> = None;
    let mut waiting = None;
    let mut pending = match which {
        Which::Saved => None,
        Which::SignIn(answers) => Some(attempt(answers, None)),
    };
    loop {
        let command = tokio::select! {
            biased;
            next = commands.recv() => match next {
                Some(command) => command,
                None => break,
            },
            result = async { pending.as_mut().expect("pending sign-in").await }, if pending.is_some() => {
                pending = None;
                match result.map_err(anyhow::Error::from).and_then(|result| result) {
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
                        let (login, view) = *ready;
                        if let Some(mut old) = current.replace(login) {
                            let _ = old.account.logout(&old.http);
                        }
                        let _ = events.send(account(AccountEvent::SignIn(SignInProgress::Done)));
                        let _ = events.send(account(AccountEvent::View(Arc::new(view))));
                    }
                    Err(error) => {
                        let _ = events.send(account(AccountEvent::SignIn(SignInProgress::Failed(
                            error.to_string(),
                        ))));
                    }
                }
                continue;
            }
        };
        match command {
            Command::Account(AccountCommand::SignIn(answers))
                if answers.network == Network::Fluxer =>
            {
                pending = Some(attempt(answers, waiting.take()));
            }
            Command::Account(AccountCommand::CancelSignIn(Network::Fluxer)) => {
                pending = None;
                waiting = None;
            }
            Command::Account(AccountCommand::Logout(Network::Fluxer)) => {
                waiting = None;
                pending = None;
                if let Some(mut login) = current.take() {
                    if let Err(error) = login.account.logout(&login.http) {
                        let _ = events.send(Event::Error(error.to_string()));
                    }
                    let _ = events.send(account(AccountEvent::Unlinked));
                }
            }
            Command::Room(room) => {
                if let Some(login) = &mut current {
                    login.command(room, &events);
                }
            }
            _ => {}
        }
    }
}

impl Login {
    fn channel(&self, room: &str) -> Option<Id> {
        let parsed = RoomId::parse(room).ok()?;
        (parsed.account() == self.id).then(|| Id::new(parsed.channel().as_str()))
    }

    fn command(&mut self, command: RoomCommand, events: &UnboundedSender<Event>) {
        let earlier = matches!(command, RoomCommand::Earlier(_));
        let room = match command {
            RoomCommand::Open(room) | RoomCommand::Present(room) => room,
            RoomCommand::Earlier(room) if self.opened.as_ref() == Some(&room) => room,
            RoomCommand::CloseRoom => {
                self.opened = None;
                self.timeline.clear();
                return;
            }
            RoomCommand::Send {
                room,
                body,
                reply,
                files,
                ..
            } => {
                let Some(channel) = self.channel(&room) else {
                    return;
                };
                let result = if files.is_empty() {
                    self.account
                        .send(&self.http, &channel, &body, reply.map(Id::new).as_ref())
                        .map(|_| ())
                        .map_err(|_| "Fluxer could not send this message.")
                } else {
                    Err("Fluxer uploads are unavailable.")
                };
                let sent = result.is_ok();
                let _ = events.send(
                    RoomEvent::SendResult {
                        room: room.clone(),
                        body,
                        result,
                    }
                    .into(),
                );
                if !sent {
                    return;
                }
                room
            }
            _ => return,
        };
        let Some(channel) = self.channel(&room) else {
            return;
        };
        let page = Page {
            limit: 50,
            cursor: if earlier {
                self.timeline
                    .first()
                    .map(|message| Cursor::Before(message.item.clone()))
            } else {
                None
            },
        };
        let direction = if earlier {
            Direction::Earlier
        } else {
            Direction::Latest
        };
        let history = match self.account.fetch_history(&self.http, &channel, &page, 1) {
            Ok(messages) => {
                let start = messages.len() < page.limit as usize;
                let mut rows: Vec<_> = messages
                    .into_iter()
                    .rev()
                    .map(|message| Arc::new(views::message(message, &self.user)))
                    .collect();
                if earlier {
                    rows.append(&mut self.timeline);
                }
                self.opened = Some(room.clone());
                self.timeline = rows;
                let _ = events.send(
                    RoomEvent::Timeline {
                        room: room.clone(),
                        messages: self.timeline.clone(),
                    }
                    .into(),
                );
                History::Loaded {
                    start,
                    present: true,
                }
            }
            Err(error) => {
                let _ = events.send(
                    RoomEvent::RoomError {
                        room: room.clone(),
                        message: error.to_string(),
                    }
                    .into(),
                );
                History::Failed
            }
        };
        let _ = events.send(
            RoomEvent::HistoryLoaded {
                room,
                direction,
                history,
            }
            .into(),
        );
    }
}
