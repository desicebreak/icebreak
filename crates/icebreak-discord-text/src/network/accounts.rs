//! The Discord accounts linked on this device, as the session runs them:
//! the active one connected, and linking, switching, removing and
//! unlinking them.

use std::sync::Arc;

use tokio::sync::mpsc::UnboundedSender;

use icebreak_model::network::Network;
use icebreak_protocol::{
    backend::{CallProvider, CallRegistry, VoiceHandle},
    chat::{AccountCommand, AccountEvent, Command, DiscordAccount, Event},
};

use super::calls::DiscordCalls;
use crate::discord_text::Chat;

/// The active account's connection, and what outlives it.
pub(super) struct Accounts {
    pub(super) chat: Option<Chat>,
    /// Why the active account isn't running, which answers the commands
    /// that need it.
    pub(super) error: Option<String>,
    /// Whether the account lists the channels hidden from it, as the app's
    /// preference says; the next account connected lists by it too.
    pub(super) show_hidden: bool,
    pub(super) events: UnboundedSender<Event>,
    voice: VoiceHandle,
    calls: CallRegistry,
    /// The running account's calls, as the voice thread is offered them.
    offered: Option<Arc<dyn CallProvider>>,
}

impl Accounts {
    /// Connects the active account, when this device has one linked.
    pub(super) fn start(
        events: UnboundedSender<Event>,
        voice: VoiceHandle,
        calls: CallRegistry,
    ) -> Self {
        let (chat, error) = match Chat::start() {
            Ok(chat) => (chat, None),
            Err(error) => (None, Some(failed(&error))),
        };
        let mut accounts = Self {
            chat,
            error,
            show_hidden: false,
            events,
            voice,
            calls,
            offered: None,
        };
        accounts.offer_calls();
        accounts
    }

    /// Connects the active account in place of the one running, which is
    /// stopped first so that what it kept goes to disk before the next one
    /// takes its files. Why it couldn't connect answers the commands that
    /// need it.
    pub(super) fn connect(&mut self) {
        self.stop(false);
        let started = Chat::start()
            .and_then(|started| started.ok_or_else(|| anyhow::anyhow!("its login wasn't saved")));
        match started {
            Ok(mut started) => {
                started.command(
                    Command::Account(AccountCommand::ShowHiddenChannels(self.show_hidden)),
                    &self.events,
                );
                self.chat = Some(started);
                self.error = None;
            }
            Err(error) => {
                let error = failed(&error);
                let _ = self.events.send(Event::Error(error.clone()));
                self.error = Some(error);
            }
        }
        self.offer_calls();
    }

    /// Offers the running account's calls, in place of those offered before.
    fn offer_calls(&mut self) {
        if let Some(offered) = self.offered.take() {
            self.calls.remove(&offered);
        }
        if let Some(chat) = &self.chat {
            let offered: Arc<dyn CallProvider> = Arc::new(DiscordCalls(chat.service()));
            self.calls.add(offered.clone());
            self.offered = Some(offered);
        }
    }

    /// Stops the running account, the active one: leaves its call and,
    /// with `log_out`, ends its session on Discord if Icebreak's QR login
    /// made it. A pasted token's session is the app or browser it came
    /// from, which stays signed in; says whether it was one. Called before
    /// the account is forgotten, which takes how it was linked.
    pub(super) fn stop(&mut self, log_out: bool) -> bool {
        if self
            .voice
            .room()
            .is_some_and(|room| Network::of(&room) == Network::Discord)
        {
            self.voice.command(icebreak_model::voice::Command::Leave);
        }
        let chat = self.chat.take();
        self.offer_calls();
        let Some(chat) = chat else {
            return false;
        };
        if !log_out {
            return false;
        }
        let origin = icebreak_discord_api::token::origin();
        let service = chat.service();
        tokio::spawn(async move {
            if let Err(error) = service.sign_out(origin).await {
                tracing::warn!(
                    error = format!("{error:#}"),
                    "could not end the Discord session"
                );
            }
        });
        !origin.ends_session()
    }

    /// Forgets every linked account on this device: leaves the call, ends
    /// the running session on Discord if Icebreak's QR login made it, and
    /// stops it; says whether that session stays, as [`Self::stop`] does.
    pub(super) fn unlink(&mut self) -> bool {
        let kept = self.stop(true);
        if let Err(error) = icebreak_discord_api::token::forget() {
            tracing::warn!(%error, "could not forget the Discord login");
        }
        self.error = None;
        kept
    }

    /// Says which accounts are linked, and which is active.
    pub(super) fn send_list(&self) {
        let listing = match icebreak_discord_api::token::listing() {
            Ok(listing) => listing,
            Err(error) => {
                tracing::warn!(%error, "could not list the Discord accounts");
                return;
            }
        };
        let accounts = listing
            .accounts
            .into_iter()
            .map(|account| DiscordAccount {
                avatar: Some(account.avatar).filter(|avatar| !avatar.is_empty()),
                id: account.id,
                name: if account.name.is_empty() {
                    account.username.clone()
                } else {
                    account.name
                },
                username: account.username,
            })
            .collect();
        let _ = self.events.send(Event::Account(
            Network::Discord,
            AccountEvent::Accounts {
                accounts,
                active: listing.active.unwrap_or_default(),
            },
        ));
    }

    pub(super) fn send(&self, event: AccountEvent) {
        let _ = self.events.send(Event::Account(Network::Discord, event));
    }

    pub(super) fn error(&self, message: &str) {
        let _ = self.events.send(Event::Error(message.into()));
    }
}

impl Drop for Accounts {
    fn drop(&mut self) {
        if let Some(offered) = self.offered.take() {
            self.calls.remove(&offered);
        }
    }
}

/// Logs why Discord couldn't start, and says so as the person sees it.
fn failed(error: &anyhow::Error) -> String {
    tracing::warn!(error = format!("{error:#}"), "could not start Discord");
    format!("Discord couldn't start: {error}")
}

/// Ends the session on Discord of a linked account that isn't running, if
/// Icebreak's QR login made it; a pasted token's stays, as the running
/// one's does.
pub(super) fn end_other_session(id: &str) {
    if !icebreak_discord_api::token::origin_of(id).ends_session() {
        return;
    }
    let Ok(token) = icebreak_discord_api::token::token_of(id) else {
        return;
    };
    tokio::spawn(async move {
        let ended = match icebreak_discord_api::api::Api::new(token) {
            Ok(api) => api.logout().await,
            Err(error) => Err(error),
        };
        if let Err(error) = ended {
            tracing::warn!(
                error = format!("{error:#}"),
                "could not end the Discord session"
            );
        }
    });
}
