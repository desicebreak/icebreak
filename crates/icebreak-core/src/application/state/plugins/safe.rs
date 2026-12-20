//! Safe mode, from the application's side: what a start makes of a session
//! (the behaviour is in the plugins area; this file holds the types)

use super::super::{Application, Effect as AppEffect};
use super::{Effect, News};
use crate::plugins::safe_mode::{self, AllOff, Kept};
use crate::plugins::state::Notice;
use crate::plugins::store::Store;
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::PluginStatus;
use std::path::{Path, PathBuf};

/// What safe mode holds for this run.
#[derive(Default)]
pub struct SafeState {
    /// The data directory the plugin store is in, once the system opened.
    pub dir: Option<PathBuf>,
    /// Whether this run read what the last one left; once a run.
    pub looked: bool,
    /// The question and the remembered set, as the lock file has them.
    pub kept: Kept,
}

/// The person's answer to "Icebreak didn't close properly".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashAnswer {
    /// Turn the plugin the evidence names off, and the rest back on.
    TurnOff,
    /// Turn every plugin off, remembering which were on for "Turn them back
    /// on" on the Plugins page.
    AllOff,
    /// Keep them: the ones held off start again.
    Keep,
}
