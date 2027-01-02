//! Audit Log, as Discord's server settings show it: who did what, newest
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use icebreak_protocol::chat::{AuditChange, AuditEntry, AuditLog, AuditQuery, AuditUser};
use icebreak_text::i18n::later;
use serde_json::Value;
use std::{collections::HashMap, sync::Arc};

mod group;
mod page;
mod render;
mod summary;
mod tables;
mod words;

pub use group::{
    Group, Known, Target, b, change, deleted_name, group, groupable, iso_seconds, kind, number,
    permission_names, plural, seconds, shown, t, target, truthy,
};
pub use page::{AuditLogPage, Unfiltered};
pub use render::{Render, hidden, line, privacy, tag_change};
pub use summary::{AuditDay, AuditItem, AuditSummary};
pub use tables::{AUDIT_ACTIONS, PERMISSION_NAMES};
pub use words::{BOLD, Piece, Span, TIME, Words};
/// How many entries Discord sends at a time; a page this long may have
/// older ones.
pub const AUDIT_PAGE: usize = 50;

/// Entries within this many seconds of the first, by the same moderator to
/// the same thing, show as one row, as in Discord's client.
pub const GROUP_SECONDS: u64 = 30 * 60;

/// The most entries a row takes in.
pub const GROUP_MOST: usize = 50;

/// Discord's epoch, in Unix milliseconds, from which snowflakes count.
pub const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// Whether an action made, changed or removed something, which colours
/// its lines' numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuditKind {
    Create,
    #[default]
    Update,
    Delete,
}

/// A line a row's arrow opens, and the items under it, such as the
/// permissions a role was granted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditLine {
    pub words: Words,
    pub items: Vec<String>,
    /// The line gives an entry's reason, its bold.
    pub reason: bool,
    /// What the field was and is now, where it changed from something.
    pub sides: Option<Box<AuditSides>>,
}

/// What a field was before a change, and after it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditSides {
    pub was: String,
    pub now: String,
}

/// A row of Audit Log: an entry, or several close together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditRow {
    /// Its oldest entry's id, from which an older page starts.
    pub id: u64,
    /// Who did it, in [`AuditLogPage::actors`]; none for AutoMod, or
    /// someone Discord didn't name.
    pub actor: Option<u32>,
    /// What was done, by Discord's number, in how many entries.
    pub action: u16,
    pub entries: u16,
    /// What it was done to, by name and id, and the channel it was in, by id.
    pub about: Box<str>,
    pub target: Option<Box<str>>,
    pub channel: Option<Box<str>>,
    pub title: Words,
    /// When its first and last entries were, in Unix seconds.
    pub start: u64,
    pub end: u64,
    pub kind: AuditKind,
    pub lines: Vec<AuditLine>,
}

/// Something done on Audit Log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuditInput {
    /// Shows only what a user did, by id, or everyone's.
    User(Option<String>),
    /// Shows only an action, by its number, or all.
    Action(Option<u16>),
    /// Fetches older entries.
    More,
    /// Opens a row's lines, by its id, or closes them.
    Toggle(u64),
    /// Shows a row's details beside the list, by its id.
    Choose(u64),
}
