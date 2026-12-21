//! The Discord account: linking it, several accounts and switching between
//! them, its status, and the game it shares.

use super::*;
#[cfg(feature = "discord")]
use icebreak_protocol::chat::DiscordAccount;

#[cfg(feature = "discord")]
fn linked_accounts(app: &mut Application, ids: &[&str], active: &str) {
    app.apply(Event::Account(
        Network::Discord,
        AccountEvent::Accounts {
            accounts: ids
                .iter()
                .map(|id| DiscordAccount {
                    id: (*id).into(),
                    username: format!("user{id}"),
                    name: format!("User {id}"),
                    avatar: None,
                })
                .collect(),
            active: active.into(),
        },
    ));
}

#[cfg(feature = "discord")]
mod account_links;
mod status_and_friends;
