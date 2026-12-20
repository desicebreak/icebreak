//! Safe mode: what a session leaves behind when it ends badly, and what the
//! next start makes of it.
//!
//! While plugins are on, each running Icebreak keeps a small record in
//! `<data>/plugins/sessions/`: which plugins are on, which it turned on,
//! updated, installed, rolled back or loaded from a folder (newest last), the
//! plugin whose answer the window was handling when it stopped responding, a
//! panic and the plugin it was handling then, and the plugins the helper
//! reported failing. Beside the record is a lock file the session holds locked
//! for as long as it runs, which is how a later start tells a session that is
//! still running (another window on the same folder) from one that died: the
//! system lets go of a dead process's locks.
//!
//! A clean end ([`end_all`]) deletes both files, as does a system that ends
//! the process with a signal while nothing hangs (see `icebreak-core`). What
//! is left at the next start is a session that didn't close properly:
//! [`previous`] reads it and [`Record::blame`] says which plugin the evidence
//! points at, if any. A plugin is only named on evidence: the window hung or
//! panicked while handling it, it was turned on, updated, installed, rolled
//! back or loaded in that session, or the helper reported it failing. With no
//! evidence and plugins on, the person is offered all of them off.
//!
//! What the person is asked, and the set "Turn all plugins off" remembers for
//! "Turn them back on", are kept in the lock file under `safe_mode`
//! ([`Kept`]), so they survive a second crash before anyone answers.

use std::collections::{BTreeMap, BTreeSet};

use std::ffi::CString;

use std::fs::File;

use std::path::{Path, PathBuf};

use std::sync::atomic::{AtomicUsize, Ordering};

use std::sync::{Arc, Mutex, OnceLock, Weak};

use std::thread::ThreadId;

use std::time::{Duration, Instant, SystemTime};

use anyhow::Result;

use serde::{Deserialize, Serialize};

use serde_json::Value;

use crate::store::Store;

mod inner;

pub use inner::*;

/// Where the running sessions' records sit, inside the plugin directory.
pub const SESSIONS: &str = "sessions";

/// How long the window may spend on one plugin's answer before the record
/// says it hung on it. Long enough that no honest answer gets there (they are
/// measured in milliseconds), short enough that a person who gives up on a
/// frozen window and kills it is still caught.
pub const HANG_AFTER: Duration = Duration::from_secs(8);

/// How often the watch looks at what the window is handling.
const WATCH_EVERY: Duration = Duration::from_millis(500);

/// How often a hang already written down is written again, with its length.
const HANG_REWRITE: Duration = Duration::from_secs(5);

/// The newest changes and failures a record keeps: blame reads the last one,
/// so a long session needn't grow the file.
const CHANGES_KEPT: usize = 32;

const FAULTS_KEPT: usize = 16;

/// The longest panic message kept.
const PANIC_WORDS: usize = 400;

/// The record's format.
const RECORD_VERSION: u32 = 1;

/// Where [`Kept`] lives in the lock file.
const LOCK_KEY: &str = "safe_mode";

/// What a session did to a plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    TurnedOn,
    Updated,
    Installed,
    RolledBack,
    /// Loaded, or loaded again, from a development folder.
    Loaded,
}

/// One change, by plugin id, with its name as it was then.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub plugin: String,
    #[serde(default)]
    pub name: String,
    pub how: How,
    /// Unix milliseconds.
    #[serde(default)]
    pub at: u64,
}

/// The window stopped responding while it handled a plugin's answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hang {
    pub plugin: String,
    #[serde(default)]
    pub name: String,
    /// How long it had been, when last written.
    pub seconds: u64,
}

/// A panic, with the plugin the panicking thread was handling, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Panicked {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub message: String,
}

/// A plugin the helper reported failing: it trapped, ran out of memory or
/// missed a deadline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub plugin: String,
    #[serde(default)]
    pub name: String,
}

/// What one session wrote down about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    #[serde(default)]
    pub version: u32,
    /// When it started, in Unix milliseconds.
    #[serde(default)]
    pub started: u64,
    #[serde(default)]
    pub pid: u32,
    /// The plugins that are on, by id, with their names.
    #[serde(default)]
    pub on: BTreeMap<String, String>,
    #[serde(default)]
    pub changed: Vec<Change>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hung: Option<Hang>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panicked: Option<Panicked>,
    #[serde(default)]
    pub faulted: Vec<Fault>,
}

/// Why a plugin is named.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// The window stopped responding while it handled the plugin's answer.
    Hung,
    /// Icebreak panicked while it handled the plugin's answer.
    Panicked,
    TurnedOn,
    Updated,
    Installed,
    RolledBack,
    Loaded,
    /// The helper reported it failing in that session.
    Faulted,
}

impl From<How> for Why {
    fn from(how: How) -> Self {
        match how {
            How::TurnedOn => Why::TurnedOn,
            How::Updated => Why::Updated,
            How::Installed => Why::Installed,
            How::RolledBack => Why::RolledBack,
            How::Loaded => Why::Loaded,
        }
    }
}

/// What the next start tells the person about a session that didn't close
/// properly, kept until they answer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crash {
    /// The plugin the evidence points at, by id; none without evidence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<Why>,
    /// How long the window hung, for [`Why::Hung`].
    #[serde(default)]
    pub seconds: u64,
    /// How many plugins were on.
    #[serde(default)]
    pub on: usize,
    /// The plugins this start held off until the person answers, which a
    /// start does only when a plugin is named: a plugin that crashes Icebreak
    /// as it starts would otherwise crash it again before the question is
    /// read.
    #[serde(default)]
    pub paused: Vec<String>,
    /// When that session started, in Unix milliseconds.
    #[serde(default)]
    pub at: u64,
}

impl Crash {
    /// What the question says happened, in the person's words.
    pub fn sentence(&self) -> String {
        let name = if self.name.is_empty() {
            self.plugin.as_deref().unwrap_or("a plugin")
        } else {
            self.name.as_str()
        };
        match self.why {
            Some(Why::Hung) => format!(
                "It stopped responding for {} s while it handled {name}.",
                self.seconds.max(HANG_AFTER.as_secs())
            ),
            Some(Why::Panicked) => format!("It hit an error while it handled {name}."),
            Some(Why::TurnedOn) => format!("The last plugin you turned on was {name}."),
            Some(Why::Updated) => format!("The last plugin you updated was {name}."),
            Some(Why::Installed) => format!("The last plugin you installed was {name}."),
            Some(Why::RolledBack) => format!("The last plugin you rolled back was {name}."),
            Some(Why::Loaded) => format!("The last plugin you loaded from a folder was {name}."),
            Some(Why::Faulted) => format!("{name} reported errors before it closed."),
            None => match self.on {
                1 => "One plugin was on, and nothing points at it.".to_owned(),
                on => format!("{on} plugins were on, and nothing points at one of them."),
            },
        }
    }
}

impl Record {
    /// What the evidence says about a session that didn't close properly:
    /// `None` when no plugin was on and nothing names one, since a crash
    /// with no plugin running is not a plugin's to answer for.
    ///
    /// The strongest evidence wins: a hang or a panic while the window
    /// handled a plugin, then the last plugin turned on, updated, installed,
    /// rolled back or loaded that is still on, then the last one the helper
    /// reported failing that is still on.
    pub fn blame(&self) -> Option<Crash> {
        let name_of = |plugin: &str, kept: &str| -> String {
            self.on
                .get(plugin)
                .filter(|name| !name.is_empty())
                .cloned()
                .unwrap_or_else(|| kept.to_owned())
        };
        let mut crash = Crash {
            on: self.on.len(),
            at: self.started,
            ..Crash::default()
        };
        let named = if let Some(hang) = &self.hung {
            crash.seconds = hang.seconds;
            Some((
                hang.plugin.clone(),
                name_of(&hang.plugin, &hang.name),
                Why::Hung,
            ))
        } else if let Some(Panicked {
            plugin: Some(plugin),
            name,
            ..
        }) = &self.panicked
        {
            Some((plugin.clone(), name_of(plugin, name), Why::Panicked))
        } else if let Some(change) = self
            .changed
            .iter()
            .rev()
            .find(|change| self.on.contains_key(&change.plugin))
        {
            Some((
                change.plugin.clone(),
                name_of(&change.plugin, &change.name),
                change.how.into(),
            ))
        } else {
            self.faulted
                .iter()
                .rev()
                .find(|fault| self.on.contains_key(&fault.plugin))
                .map(|fault| {
                    (
                        fault.plugin.clone(),
                        name_of(&fault.plugin, &fault.name),
                        Why::Faulted,
                    )
                })
        };
        match named {
            Some((plugin, name, why)) => {
                crash.plugin = Some(plugin);
                crash.name = name;
                crash.why = Some(why);
                Some(crash)
            }
            None if self.on.is_empty() => None,
            None => Some(crash),
        }
    }
}

/// What safe mode keeps in the lock file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The question about the last session, until it is answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crash: Option<Crash>,
    /// The plugins that were on when every plugin was turned off, which
    /// "Turn them back on" restores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_off: Option<AllOff>,
}

/// The set "Turn all plugins off" remembers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllOff {
    pub plugins: Vec<String>,
    /// Unix milliseconds.
    #[serde(default)]
    pub at: u64,
}

impl AllOff {
    /// The set, with `more` added: turning everything off twice remembers
    /// what was on either time, rather than the empty set of the second.
    pub fn with(previous: Option<&AllOff>, more: impl IntoIterator<Item = String>) -> AllOff {
        let mut plugins: BTreeSet<String> = previous
            .map(|previous| previous.plugins.iter().cloned().collect())
            .unwrap_or_default();
        plugins.extend(more);
        AllOff {
            plugins: plugins.into_iter().collect(),
            at: now_ms(),
        }
    }
}

impl Store {
    /// What safe mode keeps in the lock file; nothing when the file has none
    /// or can't be read.
    pub fn safe_mode(&self) -> Kept {
        self.lock_value()
            .ok()
            .and_then(|lock| lock.get(LOCK_KEY).cloned())
            .and_then(|kept| serde_json::from_value(kept).ok())
            .unwrap_or_default()
    }

    /// Writes what safe mode keeps, taking the field out when it keeps
    /// nothing. An Icebreak with nothing installed has no lock file, and gets
    /// none for an empty field.
    pub fn set_safe_mode(&self, kept: &Kept) -> Result<()> {
        if *kept == Kept::default() && !self.lock_path().exists() {
            return Ok(());
        }
        self.edit_lock(|lock| {
            let Some(object) = lock.as_object_mut() else {
                anyhow::bail!("the lock file isn't an object");
            };
            if *kept == Kept::default() {
                object.remove(LOCK_KEY);
            } else {
                object.insert(LOCK_KEY.to_owned(), serde_json::to_value(kept)?);
            }
            Ok(())
        })
    }

    /// Turns off, in the lock file and before anything reads it to start
    /// them, those of `plugins` that are installed and on, and answers with
    /// the ones it turned off.
    pub fn hold_off(&self, plugins: &[String]) -> Result<Vec<String>> {
        let mut held = Vec::new();
        self.edit_lock(|lock| {
            let Some(entries) = lock.get_mut("plugins").and_then(Value::as_object_mut) else {
                return Ok(());
            };
            for plugin in plugins {
                let Some(entry) = entries.get_mut(plugin).and_then(Value::as_object_mut) else {
                    continue;
                };
                if entry.get("enabled").and_then(Value::as_bool) == Some(true) {
                    entry.insert("enabled".to_owned(), Value::Bool(false));
                    held.push(plugin.clone());
                }
            }
            Ok(())
        })?;
        Ok(held)
    }
}

/// The running sessions, for the panic hook and the watch.
static LIVE: Mutex<Vec<Weak<Inner>>> = Mutex::new(Vec::new());

/// Each session contributes once from the first detected hang until its
/// answer finishes. A signal handler can check the total without a lock.
static HUNG_SESSIONS: AtomicUsize = AtomicUsize::new(0);

/// The first session's record and lock file, for a signal handler, which
/// may not allocate or take a lock.
static ENDING: OnceLock<(CString, CString)> = OnceLock::new();

/// One running Icebreak's record. Clones share it.
#[derive(Clone)]
pub struct Session {
    inner: Arc<Inner>,
}

#[cfg(test)]
mod tests;
