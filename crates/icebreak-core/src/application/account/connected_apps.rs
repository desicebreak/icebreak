//! Settings' Connected Apps: the accounts linked to the Discord account and
//! the apps it authorized, loaded as the page opens and again whenever
//! Discord says the links changed. See "Connected Apps" in
//! docs/discord/people.md.

use crate::application::account::prelude::*;
use crate::application::state::connected_apps::*;
use crate::application::*;
use crate::chat::{AuthorizedApp, ConnectedApps, LinkedAccount};
use std::collections::HashSet;

#[doc(hidden)]
pub trait ConnectedAppsActions {
    /// Lists the linked accounts and authorized apps, as the page opens.
    fn load_connected_apps(&mut self) -> Vec<Effect>;
    fn connected_apps_loaded(&mut self, result: Result<ConnectedApps, String>);
    /// Discord said the links changed: the open page lists them again.
    #[cfg(feature = "discord")]
    fn connections_changed(&mut self, changes: u64) -> Vec<Effect>;
    /// Shows a linked account on the profile or not, or what it does as
    /// the status; the switch moves at once, and back if Discord refuses.
    fn set_linked_account(
        &mut self,
        kind: String,
        id: String,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    ) -> Vec<Effect>;
    fn remove_linked_account(&mut self, kind: String, id: String) -> Vec<Effect>;
    fn linked_account_changed(
        &mut self,
        kind: String,
        id: String,
        result: Result<Option<LinkedAccount>, String>,
    ) -> Vec<Effect>;
    /// Asks where to sign in to the service `kind`, to open it in the
    /// browser, where Discord's site finishes the link.
    fn link_account(&mut self, kind: String) -> Vec<Effect>;
    fn link_account_at(&mut self, kind: String, result: Result<String, String>) -> Vec<Effect>;
    fn deauthorize(&mut self, id: String) -> Vec<Effect>;
    fn deauthorized(&mut self, id: String, result: Result<(), String>);
}

/// A linked account's key in [`ConnectedAppsPage::busy`].
pub fn account_key(kind: &str, id: &str) -> String {
    format!("{kind}/{id}")
}
impl ConnectedAppsActions for Application {
    fn load_connected_apps(&mut self) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        page.opened = true;
        if page.loading {
            return vec![];
        }
        page.loading = true;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::LoadConnectedApps,
        ))]
    }

    fn connected_apps_loaded(&mut self, result: Result<ConnectedApps, String>) {
        let page = &mut self.state.connected_apps;
        page.loading = false;
        match result {
            Ok(loaded) => {
                if page
                    .linked_in_browser
                    .as_ref()
                    .is_some_and(|kind| loaded.accounts.iter().any(|account| &account.kind == kind))
                {
                    page.linked_in_browser = None;
                }
                page.accounts = loaded.accounts;
                page.apps = loaded.apps;
                page.error = None;
            }
            Err(error) => page.error = Some(error),
        }
    }

    #[cfg(feature = "discord")]
    fn connections_changed(&mut self, changes: u64) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        if page.changes == changes {
            return vec![];
        }
        page.changes = changes;
        if !page.opened {
            return vec![];
        }
        self.load_connected_apps()
    }

    fn set_linked_account(
        &mut self,
        kind: String,
        id: String,
        on_profile: Option<bool>,
        show_activity: Option<bool>,
    ) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        let Some(account) = page
            .accounts
            .iter_mut()
            .find(|account| account.kind == kind && account.id == id)
        else {
            return vec![];
        };
        if let Some(on) = on_profile {
            account.on_profile = on;
        }
        if let Some(on) = show_activity {
            account.show_activity = on;
        }
        page.busy.insert(account_key(&kind, &id));
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SetLinkedAccount {
                kind,
                id,
                on_profile,
                show_activity,
            },
        ))]
    }

    fn remove_linked_account(&mut self, kind: String, id: String) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        if !page.busy.insert(account_key(&kind, &id)) {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::RemoveLinkedAccount { kind, id },
        ))]
    }

    fn linked_account_changed(
        &mut self,
        kind: String,
        id: String,
        result: Result<Option<LinkedAccount>, String>,
    ) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        page.busy.remove(&account_key(&kind, &id));
        let place = page
            .accounts
            .iter()
            .position(|account| account.kind == kind && account.id == id);
        match (result, place) {
            (Ok(Some(account)), Some(place)) => {
                page.accounts[place] = account;
                page.error = None;
            }
            (Ok(None), Some(place)) => {
                page.accounts.remove(place);
                page.error = None;
            }
            (Ok(_), None) => {}
            // What the switch showed is no longer so: list them again.
            (Err(error), _) => {
                page.error = Some(error);
                return self.load_connected_apps();
            }
        }
        vec![]
    }

    fn link_account(&mut self, kind: String) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        if page.linking.is_some() {
            return vec![];
        }
        page.linking = Some(kind.clone());
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::LinkAccount { kind },
        ))]
    }

    fn link_account_at(&mut self, kind: String, result: Result<String, String>) -> Vec<Effect> {
        let page = &mut self.state.connected_apps;
        if page.linking.as_ref() != Some(&kind) {
            return vec![];
        }
        page.linking = None;
        match result {
            Ok(url) => {
                page.error = None;
                page.linked_in_browser = Some(kind);
                vec![Effect::OpenPage(url)]
            }
            Err(error) => {
                page.error = Some(error);
                vec![]
            }
        }
    }

    fn deauthorize(&mut self, id: String) -> Vec<Effect> {
        if !self.state.connected_apps.busy.insert(id.clone()) {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::Deauthorize { id },
        ))]
    }

    fn deauthorized(&mut self, id: String, result: Result<(), String>) {
        let page = &mut self.state.connected_apps;
        page.busy.remove(&id);
        match result {
            Ok(()) => {
                page.apps.retain(|app| app.id != id);
                page.error = None;
            }
            Err(error) => page.error = Some(error),
        }
    }
}
