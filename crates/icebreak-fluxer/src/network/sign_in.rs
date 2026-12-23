//! How a session comes to be signed in: with what the form holds, or with the
//! login saved on this device.

use std::{path::PathBuf, time::Duration};

use icebreak_protocol::{
    backend::{CODE, SignInAnswers},
    chat::AccountView,
};
use tokio::sync::oneshot;

use super::{Login, saved};
use crate::{
    error::{Error, Secret},
    http::{self, Bounds},
    id::FluxerAccountId,
    instance::{self, AddressPolicy},
    service::{Account, Parts, SignIn, SignInStep as Step},
    transport::{Http, System},
};

pub(super) struct Challenge {
    flow: SignIn,
    http: Http,
}

pub(super) struct Ready {
    pub login: Login,
    pub view: AccountView,
    /// A new sign-in's token, to be saved; none for a login already saved.
    pub token: Option<Secret>,
}

pub(super) enum Outcome {
    Ready(Box<Ready>),
    Waiting(Box<Challenge>, Option<String>),
    /// No login is saved here.
    NotSaved,
    /// The saved login's instance couldn't be reached, and why.
    Unreachable(saved::Record, String),
}

pub(super) type Pending = oneshot::Receiver<anyhow::Result<Outcome>>;

/// Reads what the instance at `origin` offers. Only the local test instance
/// named in the environment may be reached without TLS.
fn discover(origin: &str) -> anyhow::Result<Challenge> {
    let local = std::env::var("ICEBREAK_FLUXER_TEST_SERVER").is_ok_and(|server| {
        server == origin
            && url::Url::parse(origin).is_ok_and(|url| url.host_str() == Some("127.0.0.1"))
    });
    let http = Http::new(Bounds::default())?;
    let flow = SignIn::start(
        origin,
        AddressPolicy { allow_local: local },
        local,
        &http,
        &System,
        &instance::Bounds::default(),
    )
    .map_err(|why| anyhow::anyhow!("{why}"))?;
    Ok(Challenge { flow, http })
}

/// The signed-in session of `user` with `token`.
fn login_of(challenge: Challenge, record: saved::Record, token: Secret) -> anyhow::Result<Login> {
    let Challenge { flow, http } = challenge;
    let id = record.id()?;
    let account = Account::new(Parts {
        key: flow.key(id, &record.user)?,
        discovered: flow.discovered().clone(),
        session: http::Session {
            token,
            language: "en".into(),
            user_agent: format!("Icebreak/{}", env!("CARGO_PKG_VERSION")),
        },
        retry_cap: Duration::from_secs(30),
        max_messages: 100,
        max_open_rooms: 4,
        max_active_guilds: 2,
        bounds: Bounds::default(),
    });
    Ok(Login::new(account, http, id, record))
}

fn login(answers: SignInAnswers, waiting: Option<Box<Challenge>>) -> anyhow::Result<Outcome> {
    if let [(CODE, code)] = answers.answers.as_slice() {
        let Some(mut challenge) = waiting else {
            anyhow::bail!("Start sign-in again to request a new code.");
        };
        let step = challenge
            .flow
            .spend_code(Secret::new(code), &challenge.http)?;
        return finish(*challenge, step);
    }
    let mut challenge = discover(answers.get("instance"))?;
    let step = challenge.flow.spend(
        Secret::new(answers.get("password")),
        answers.get("identity"),
        None,
        None,
        &challenge.http,
    )?;
    finish(challenge, step)
}

fn finish(mut challenge: Challenge, step: Step) -> anyhow::Result<Outcome> {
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
    challenge.flow.name_itself(&challenge.http, &mut signed)?;
    let record = saved::Record {
        account: FluxerAccountId::new().to_string(),
        instance: challenge.flow.origin().to_string(),
        user: signed.user,
        name: signed.name.clone(),
    };
    let token = signed.session.token;
    let mut login = login_of(challenge, record, token.clone())?;
    let view = login.view(signed.name).inspect_err(|_| {
        let _ = login.account.logout(&login.http);
    })?;
    Ok(Outcome::Ready(Box::new(Ready {
        login,
        view,
        token: Some(token),
    })))
}

/// The session of a saved login, from what its instance says now.
fn reach(mut record: saved::Record, token: Secret) -> anyhow::Result<Ready> {
    let challenge = discover(&record.instance)?;
    let mut login = login_of(challenge, record.clone(), token)?;
    let name = login.account.me(&login.http)?.display_name().to_owned();
    record.name.clone_from(&name);
    login.record = record;
    let view = login.view(name)?;
    Ok(Ready {
        login,
        view,
        token: None,
    })
}

/// Signs in with the login saved in `root`. A token the instance no longer
/// takes is forgotten; any other failure keeps it for another try.
fn saved_login(root: PathBuf) -> anyhow::Result<Outcome> {
    let store = saved::store();
    let Some((record, token)) = saved::load(store, &root)? else {
        return Ok(Outcome::NotSaved);
    };
    match reach(record.clone(), token) {
        Ok(ready) => {
            if ready.login.record != record {
                // Only the name it shows under while unreachable is at stake.
                let _ = saved::write(&root, &ready.login.record);
            }
            Ok(Outcome::Ready(Box::new(ready)))
        }
        Err(error) if matches!(error.downcast_ref(), Some(Error::AuthExpired)) => {
            saved::forget(store, &root)?;
            anyhow::bail!("Fluxer signed this device out. Sign in again.");
        }
        Err(error) => Ok(Outcome::Unreachable(record, error.to_string())),
    }
}

/// Dropping the receiver cancels publication even if discovery or login is
/// still waiting on HTTP. Revoke a session the window no longer wants.
pub(super) fn attempt(answers: SignInAnswers, waiting: Option<Box<Challenge>>) -> Pending {
    let (sender, receiver) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        if let Err(Ok(Outcome::Ready(ready))) = sender.send(login(answers, waiting)) {
            let mut login = ready.login;
            let _ = login.account.logout(&login.http);
        }
    });
    receiver
}

pub(super) fn restore(root: PathBuf) -> Pending {
    let (sender, receiver) = oneshot::channel();
    tokio::task::spawn_blocking(move || {
        let _ = sender.send(saved_login(root));
    });
    receiver
}
