//! The Discord session's task: it waits on the linked account's
//! connection, on a login under way, and on the commands the router hands
//! it, and carries out those that change which account runs.

use std::ops::ControlFlow;

use tokio::sync::mpsc::UnboundedReceiver;

use icebreak_protocol::{
    backend::{SessionContext, SignInAnswers, SignInProgress, Which},
    chat::{AccountCommand, AccountEvent, Command, Route},
};

use super::{
    accounts::{Accounts, end_other_session},
    linking::{self, Attempt, Linked},
    password,
};
use crate::discord_text::{self, NOT_LINKED, Wake};

/// What woke the session.
#[allow(
    clippy::large_enum_variant,
    reason = "one lives at a time, on the task's stack, so boxing would only add allocations"
)]
enum Woke {
    Command(Option<Command>),
    Discord(Wake),
    Linked(Linked),
}

/// The session's state beside its accounts: whether the window signs in
/// with it, and the login under way.
struct Session {
    accounts: Accounts,
    signs_in_window: bool,
    linking: Option<Attempt>,
}

/// Runs the session until its commands end, or, as the window's account,
/// until it signs out or finds no account to run. Signing in, it links an
/// account first, and waits for one while that fails.
pub(super) async fn run(
    context: SessionContext,
    which: Which,
    mut commands: UnboundedReceiver<Command>,
) {
    let SessionContext {
        events,
        voice,
        calls,
        signs_in_window,
        ..
    } = context;
    let mut session = Session {
        accounts: Accounts::start(events.clone(), voice, calls),
        signs_in_window,
        linking: None,
    };
    let linked = session.accounts.chat.is_some();
    match which {
        Which::SignIn(answers) if !linked => session.link(answers),
        _ if signs_in_window && !linked => {
            let accounts = &session.accounts;
            let refused = accounts
                .error
                .as_deref()
                .unwrap_or("Link your Discord account to sign in.");
            accounts.error(refused);
            return;
        }
        _ => {
            if let Some(error) = &session.accounts.error {
                session.accounts.error(error);
            }
            session.connected();
        }
    }
    loop {
        let woke = {
            let Session {
                accounts, linking, ..
            } = &mut session;
            let discord = async {
                match accounts.chat.as_mut() {
                    Some(chat) => chat.wait().await,
                    None => std::future::pending().await,
                }
            };
            let linked = async {
                match linking.as_mut() {
                    Some(attempt) => (&mut attempt.task).await.unwrap_or(Linked::Ended),
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                command = commands.recv() => Woke::Command(command),
                wake = discord => Woke::Discord(wake),
                linked = linked => Woke::Linked(linked),
            }
        };
        match woke {
            Woke::Command(None) => break,
            Woke::Command(Some(command)) => {
                if session.command(command).is_break() {
                    break;
                }
            }
            Woke::Discord(wake) => {
                if let Some(chat) = session.accounts.chat.as_mut() {
                    chat.handle(wake, &events);
                }
            }
            Woke::Linked(linked) => session.linked(linked),
        }
    }
    session.stop_linking();
}

impl Session {
    /// Starts linking an account with these answers, in place of a login
    /// under way.
    fn link(&mut self, answers: SignInAnswers) {
        self.stop_linking();
        self.linking = Some(linking::start(&answers, &self.accounts.events));
    }

    /// Passes what the person did with a challenge to the sign-in waiting
    /// on it.
    fn reply(&self, answers: &SignInAnswers) {
        let waiting = self
            .linking
            .as_ref()
            .and_then(|attempt| attempt.replies.as_ref());
        let sent = waiting
            .zip(password::reply(answers))
            .is_some_and(|(waiting, reply)| waiting.send(reply).is_ok());
        if !sent {
            self.accounts
                .send(AccountEvent::SignIn(SignInProgress::Failed(
                    "That sign-in ended. Sign in again.".into(),
                )));
        }
    }

    fn stop_linking(&mut self) {
        if let Some(attempt) = self.linking.take() {
            attempt.task.abort();
        }
    }

    /// A login ended: a new code replaces one that expired, and a linked
    /// account connects in place of the one running.
    fn linked(&mut self, linked: Linked) {
        let Some(attempt) = self.linking.take() else {
            return;
        };
        match linked {
            Linked::Expired => {
                if let Some(again) = attempt.again {
                    self.link(again);
                }
            }
            Linked::Ended => {}
            Linked::Done => {
                let replacing = self.accounts.chat.is_some();
                self.accounts.connect();
                if replacing {
                    self.accounts.send(AccountEvent::Switched);
                    self.accounts.send_list();
                } else {
                    self.connected();
                }
            }
        }
    }

    /// Says which accounts are linked; the window signing in with this
    /// one, which has no sign-in of its own, hears it signed in.
    fn connected(&self) {
        self.accounts.send_list();
        if self.signs_in_window {
            self.accounts.send(AccountEvent::Connected {
                user: "Discord".into(),
                trusted: true,
                storage: linking::login_storage(),
            });
        }
    }

    /// Carries out a command for Discord, or for every network; breaks once
    /// the window's account signed out or stopped signing in, and none is
    /// left.
    fn command(&mut self, command: Command) -> ControlFlow<()> {
        match command {
            Command::Account(AccountCommand::SignIn(answers)) => {
                if answers.answers_challenge() {
                    self.reply(&answers);
                } else {
                    self.link(answers);
                }
            }
            Command::Account(AccountCommand::CancelSignIn(_)) => {
                self.stop_linking();
                if self.signs_in_window && self.accounts.chat.is_none() {
                    return ControlFlow::Break(());
                }
            }
            command => return command_for(&mut self.accounts, command, self.signs_in_window),
        }
        ControlFlow::Continue(())
    }
}

/// Carries out a command for Discord, or for every network; breaks once
/// the window's account signed out and none is left.
fn command_for(
    accounts: &mut Accounts,
    command: Command,
    signs_in_window: bool,
) -> ControlFlow<()> {
    if matches!(command.route(), Route::Every) {
        if let Some(chat) = accounts.chat.as_mut() {
            chat.command(command, &accounts.events);
        }
        return ControlFlow::Continue(());
    }
    match command {
        Command::Account(AccountCommand::ShowHiddenChannels(show)) => {
            accounts.show_hidden = show;
            run_command(accounts, command);
        }
        Command::Account(AccountCommand::SwitchAccount(_, id)) => {
            match icebreak_discord_api::token::switch(&id) {
                Ok(()) => {
                    accounts.connect();
                    accounts.send(AccountEvent::Switched);
                }
                Err(error) => {
                    tracing::warn!(%error, "could not switch the Discord account");
                    accounts.error("Could not switch to that Discord account.");
                }
            }
            accounts.send_list();
        }
        Command::Account(AccountCommand::RemoveAccount(_, id)) => {
            remove(accounts, &id);
            accounts.send_list();
        }
        Command::Account(AccountCommand::Unlink) => {
            let kept = accounts.unlink();
            accounts.send(AccountEvent::Unlinked);
            if kept {
                accounts.send(AccountEvent::SessionKept);
            }
            accounts.send_list();
        }
        // The active account logs out, and another one, if linked, takes
        // its place.
        Command::Account(AccountCommand::Logout(_)) => return log_out(accounts, signs_in_window),
        command => run_command(accounts, command),
    }
    ControlFlow::Continue(())
}

/// The running account carries it out, or says why there's none to.
fn run_command(accounts: &mut Accounts, command: Command) {
    match accounts.chat.as_mut() {
        Some(chat) => chat.command(command, &accounts.events),
        None => discord_text::without(
            command,
            accounts.error.as_deref().unwrap_or(NOT_LINKED),
            &accounts.events,
        ),
    }
}

/// Forgets the account `id`. The active one's session ends, if
/// Icebreak's QR login made it, and the next account, if any, takes its
/// place.
fn remove(accounts: &mut Accounts, id: &str) {
    let active = icebreak_discord_api::token::listing()
        .ok()
        .and_then(|listing| listing.active);
    if active.as_deref() != Some(id) {
        end_other_session(id);
        if let Err(error) = icebreak_discord_api::token::forget_account(id) {
            tracing::warn!(%error, "could not forget the Discord login");
            accounts.error("Could not log out of that Discord account.");
        }
        return;
    }
    let kept = accounts.stop(true);
    match icebreak_discord_api::token::forget_account(id) {
        Ok(Some(_)) => {
            accounts.connect();
            accounts.send(AccountEvent::Switched);
        }
        Ok(None) => {
            accounts.error = None;
            accounts.send(AccountEvent::Unlinked);
            if kept {
                accounts.send(AccountEvent::SessionKept);
            }
        }
        Err(error) => {
            tracing::warn!(%error, "could not forget the Discord login");
            accounts.error("Could not log out of that Discord account.");
        }
    }
}

/// The active account logs out: another linked one takes its place, or
/// none is left. Then, when the window signed in with Discord, the session
/// ends; beside another network's, it waits for an account to be linked.
fn log_out(accounts: &mut Accounts, signs_in_window: bool) -> ControlFlow<()> {
    let mut kept = false;
    let active = icebreak_discord_api::token::listing()
        .ok()
        .and_then(|listing| listing.active);
    if let Some(active) = active {
        kept = accounts.stop(true);
        if matches!(
            icebreak_discord_api::token::forget_account(&active),
            Ok(Some(_))
        ) {
            accounts.connect();
            accounts.send(AccountEvent::Switched);
            accounts.send_list();
            return ControlFlow::Continue(());
        }
    }
    accounts.send(AccountEvent::LoggedOut);
    // After the reset, for the sign-in screen to say.
    if kept {
        accounts.send(AccountEvent::SessionKept);
    }
    if !signs_in_window {
        accounts.send_list();
        return ControlFlow::Continue(());
    }
    ControlFlow::Break(())
}
