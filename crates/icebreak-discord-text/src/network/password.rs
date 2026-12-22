//! A password sign-in's task: it runs
//! [`icebreak_discord_api::password_login`], tells the window each step and
//! keeps the login it ends with.

use icebreak_discord_api::{
    password_login::{self, Reply, Step, Zeroizing},
    token,
};
use icebreak_protocol::backend::{CODE, FACTOR, SignInAnswers, SignInProgress};
use tokio::sync::mpsc::UnboundedReceiver;

use super::linking::{Linked, failed};

/// What the person did with a challenge, from the window's answers.
pub(super) fn reply(answers: &SignInAnswers) -> Option<Reply> {
    match answers.answers.as_slice() {
        [(CODE, code)] => Some(Reply::Code(code.clone())),
        [(FACTOR, way)] => Some(Reply::Use(way.clone())),
        _ => None,
    }
}

/// Signs in with an email or phone number and a password, telling
/// `progress` how it goes until it ends.
pub(super) async fn sign_in(
    login: String,
    password: Zeroizing<String>,
    replies: UnboundedReceiver<Reply>,
    progress: impl Fn(SignInProgress),
) -> Linked {
    // Before the password goes: a session Discord starts is lost with a
    // login that can't be kept.
    if let Err(error) = token::check() {
        tracing::warn!(error = format!("{error:#}"), "could not sign in to Discord");
        progress(failed(&error));
        return Linked::Ended;
    }
    let signed_in = password_login::sign_in(&login, password, replies, |step| {
        progress(match step {
            Step::Captcha(page) => SignInProgress::Captcha(page),
            Step::Challenge(challenge) => SignInProgress::Challenge(challenge),
        });
    })
    .await;
    let kept = match signed_in {
        Ok(login) => token::store_as(&login, token::Origin::Password),
        Err(error) => {
            tracing::warn!(error = format!("{error:#}"), "could not sign in to Discord");
            progress(SignInProgress::Failed(error.to_string()));
            return Linked::Ended;
        }
    };
    match kept {
        Ok(()) => {
            progress(SignInProgress::Done);
            Linked::Done
        }
        Err(error) => {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not keep the Discord login"
            );
            progress(failed(&error));
            Linked::Ended
        }
    }
}
