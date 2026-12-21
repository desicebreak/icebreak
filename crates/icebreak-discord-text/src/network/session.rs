//! The Discord session's task: it waits on the linked account's
//! connection and on the commands the router hands it, and carries out
//! those that change which account runs.

use std::ops::ControlFlow;

use tokio::sync::mpsc::UnboundedReceiver;

use icebreak_protocol::{
    backend::SessionContext,
    chat::{AccountCommand, AccountEvent, Command, Route},
};

use super::accounts::{Accounts, end_other_session};
use crate::discord_text::{self, NOT_LINKED, Wake};

/// What woke the session.
#[allow(
    clippy::large_enum_variant,
    reason = "one lives at a time, on the task's stack, so boxing would only add allocations"
)]
enum Woke {
    Command(Option<Command>),
    Discord(Wake),
}

/// Runs the session until its commands end, or, as the window's account,
/// until it signs out or finds no account to run.
pub(super) async fn run(context: SessionContext, mut commands: UnboundedReceiver<Command>) {
    let SessionContext {
        events,
        voice,
        calls,
        signs_in_window,
        ..
    } = context;
    let mut accounts = Accounts::start(events.clone(), voice, calls);
    if signs_in_window && accounts.chat.is_none() {
        let refused = accounts
            .error
            .as_deref()
            .unwrap_or("Link your Discord account to sign in.");
        accounts.error(refused);
        return;
    }
    if let Some(error) = &accounts.error {
        accounts.error(error);
    }
    accounts.send_list();
    if signs_in_window {
        // The window signs in with this account, which has no sign-in of
        // its own: the account linked on this device is it.
        accounts.send(AccountEvent::Connected {
            user: "Discord".into(),
            trusted: true,
            storage: crate::discord_link::login_storage(),
        });
    }
    loop {
        let woke = {
            let discord = async {
                match accounts.chat.as_mut() {
                    Some(chat) => chat.wait().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                command = commands.recv() => Woke::Command(command),
                wake = discord => Woke::Discord(wake),
            }
        };
        match woke {
            Woke::Command(None) => break,
            Woke::Command(Some(command)) => {
                if command_for(&mut accounts, command, signs_in_window).is_break() {
                    break;
                }
            }
            Woke::Discord(wake) => {
                if let Some(chat) = accounts.chat.as_mut() {
                    chat.handle(wake, &events);
                }
            }
        }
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
        Command::Account(AccountCommand::Start) => {
            // Linking saved the login and made it the active one.
            let replacing = accounts.chat.is_some();
            accounts.connect();
            if replacing {
                accounts.send(AccountEvent::Switched);
            }
            accounts.send_list();
        }
        Command::Account(AccountCommand::SwitchAccount(id)) => {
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
        Command::Account(AccountCommand::RemoveAccount(id)) => {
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
