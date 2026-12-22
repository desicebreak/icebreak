//! Discord as one of the networks a program registers: its session, which
//! runs the linked account and manages the others saved on this device
//! (`accounts`), links new ones (`linking`), and offers the running
//! account's calls to the voice thread.

use std::path::Path;

use icebreak_model::network::NetworkInfo;
use icebreak_protocol::backend::{
    Linked, Network, SavedAccount, Session, SessionContext, SettingSpec, SettingValue, SignInFlow,
    Which,
};

mod accounts;
mod checks;
mod linking;
mod links;
mod password;
mod session;
mod settings;

pub use linking::login_storage;

#[cfg(test)]
mod tests;

/// Discord, through the accounts linked on this device; see
/// docs/discord/README.md.
pub struct DiscordNetwork;

impl Network for DiscordNetwork {
    fn info(&self) -> &'static NetworkInfo {
        &icebreak_model::network::DISCORD
    }

    /// The linked accounts; the active one only while its login loads, as
    /// a test server's does with none listed.
    fn saved(&self, _root: &Path) -> Vec<SavedAccount> {
        let loads = icebreak_discord_api::token::load().is_ok();
        let Ok(listing) = icebreak_discord_api::token::listing() else {
            return Vec::from_iter(loads.then(|| SavedAccount {
                id: String::new(),
                name: String::new(),
                active: true,
            }));
        };
        listing
            .accounts
            .into_iter()
            .map(|account| SavedAccount {
                active: loads && listing.active.as_deref() == Some(account.id.as_str()),
                name: if account.name.is_empty() {
                    account.username
                } else {
                    account.name
                },
                id: account.id,
            })
            .collect()
    }

    fn sign_in(&self) -> &'static SignInFlow {
        &linking::SIGN_IN
    }

    /// Starts the session; signing in, it links the account first.
    fn start(&self, context: SessionContext, which: Which) -> anyhow::Result<Session> {
        let (commands, receiver) = tokio::sync::mpsc::unbounded_channel();
        let runtime = context.runtime.clone();
        let task = runtime.spawn(session::run(context, which, receiver));
        Ok(Session { commands, task })
    }

    fn schemes(&self) -> &'static [&'static str] {
        links::SCHEMES
    }

    fn link(&self, link: &str) -> Option<Linked> {
        links::open(link)
    }

    fn settings(&self) -> &'static [SettingSpec] {
        settings::SETTINGS
    }

    fn apply(&self, key: &str, value: &SettingValue) -> Result<(), String> {
        settings::apply(key, value)
    }

    fn prepare(&self, root: &Path) {
        checks::keep_files(root);
    }

    fn check_build(&self) {
        checks::check_build();
    }
}
