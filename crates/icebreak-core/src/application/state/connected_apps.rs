//! Settings' Connected Apps: the accounts linked to the Discord account and
//! (the behaviour is in the account area; this file holds the types)

use super::*;
use crate::chat::{AuthorizedApp, ConnectedApps, LinkedAccount};
use std::collections::HashSet;

/// What Connected Apps shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectedAppsPage {
    /// Whether the page was opened, so Discord's word that the links
    /// changed loads them again.
    pub opened: bool,
    pub loading: bool,
    /// Why the last load, or the last change, failed.
    pub error: Option<String>,
    pub accounts: Vec<LinkedAccount>,
    pub apps: Vec<AuthorizedApp>,
    /// Linked accounts (`kind/id`) and apps (their id) waiting on Discord.
    pub busy: HashSet<String>,
    /// The service whose sign-in page is being asked for.
    pub linking: Option<String>,
    /// The service whose sign-in page opened in the browser, until the
    /// account shows up.
    pub linked_in_browser: Option<String>,
    /// Discord's count of changes to the links the list was loaded after.
    pub changes: u64,
}
