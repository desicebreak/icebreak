//! What a person allowed a plugin, per host, and which of those survive a
//! restart.
//!
//! A manifest lists the hosts a plugin means to reach; a person may still need
//! to agree to one, and may take that agreement back. What they answered is
//! kept here, in `grants.toml` in the plugin directory, so a decision made once
//! is not asked for again on every start, and the answers that were only meant
//! for this run are kept in memory where they vanish when the app exits.
//!
//! Only hosts are stored, never URLs and never a token: an allow for
//! `api.example.com` says which server may be contacted, and says nothing about
//! what may be sent to it. The gate consults this on every request rather than
//! remembering an answer, so taking a grant back stops the next request and not
//! the next start.
//!
//! The file is written atomically — beside it, then renamed over it — so a
//! crash mid-write leaves the previous answers rather than half of a file. A
//! file that isn't the shape this build writes is not trusted at all: it is
//! moved aside with its contents intact and a line in the log, and the app
//! starts with nothing granted, because a grants file that can't be read is a
//! reason to ask the person again, never a reason to guess.

use std::collections::{BTreeMap, BTreeSet};

use std::path::{Path, PathBuf};

use std::sync::{PoisonError, RwLock};

use anyhow::{Context, Result};

use icebreak_plugin_api::PluginId;

use icebreak_plugin_api::capability::HostPattern;

use serde::{Deserialize, Serialize};

use std::time::{Duration, Instant};

use icebreak_plugin_api::limits;

mod quarantine;

/// The shape of `grants.toml`. A file with another number was written by
/// another version and is refused rather than read as if it were this one.
const VERSION: u32 = 1;

/// How long an answer lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lasts {
    /// Until the app exits.
    Session,
    /// In `grants.toml`, so it is still there next time.
    Stored,
}

/// One plugin's hosts, as the file holds them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Held {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    allowed: BTreeSet<HostPattern>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    denied: BTreeSet<HostPattern>,
}

/// The file's contents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    plugins: BTreeMap<PluginId, Held>,
}

impl Default for Stored {
    fn default() -> Self {
        Stored {
            version: VERSION,
            plugins: BTreeMap::new(),
        }
    }
}

/// What this session added to the file's answers.
#[derive(Clone, Debug, Default)]
struct Session {
    allowed: BTreeSet<HostPattern>,
    denied: BTreeSet<HostPattern>,
}

/// A plugin as this session has seen it: the answers, and what is on screen.
#[derive(Clone, Debug, Default)]
struct Runtime {
    session: Session,
    /// Dialogs the person answered no to, which is what silences the rest.
    denials: u32,
    /// Prompts refused without asking, once its dialogs were silenced.
    silenced: u32,
    /// The host whose dialog is open, if one is, and when it opened. A dialog
    /// left unanswered stops counting after [`limits::CONSENT_WINDOW_MS`], so a
    /// window closed by accident doesn't silence the plugin until someone edits
    /// `grants.toml`.
    open: Option<HostPattern>,
    opened_at: Option<Instant>,
}

#[derive(Debug, Default)]
struct State {
    stored: Stored,
    runtime: BTreeMap<PluginId, Runtime>,
}

/// What a request for one host is waiting on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The person said yes, this run or an earlier one.
    Allowed,
    /// The person said no, or the plugin has used up its prompts.
    Denied { reason: String },
    /// A dialog about this host is already up; the same answer completes this
    /// request, so nothing is asked twice.
    Joined,
    /// Nothing about this host is on screen: open a dialog for it.
    Asked,
    /// A dialog about another host for this plugin is up. Only one is open at a
    /// time, so the person answers about one server at a time.
    Busy,
}

/// The answers a plugin has, per host.
#[derive(Debug)]
pub struct Grants {
    path: PathBuf,
    state: RwLock<State>,
}

#[cfg(test)]
mod tests;
