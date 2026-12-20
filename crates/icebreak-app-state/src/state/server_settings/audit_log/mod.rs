//! Audit Log, as Discord's server settings show it: who did what, newest
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use icebreak_protocol::chat::{AuditChange, AuditEntry, AuditLog, AuditQuery, AuditUser};
use icebreak_text::i18n::later;
use serde_json::Value;
use std::collections::HashMap;

mod group;
mod render;
mod tables;
mod words;

pub use group::{
    Group, Known, Target, b, change, deleted_name, group, groupable, iso_seconds, kind, number,
    permission_names, plural, seconds, shown, t, target, truthy,
};
pub use render::{Render, hidden, line, privacy, tag_change};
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditKind {
    Create,
    Update,
    Delete,
}

/// A line a row's arrow opens, and the items under it, such as the
/// permissions a role was granted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditLine {
    pub words: Words,
    pub items: Vec<String>,
}

/// A row of Audit Log: an entry, or several close together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditRow {
    /// Its oldest entry's id, from which an older page starts.
    pub id: u64,
    /// Who did it, in [`AuditLogPage::actors`]; none for AutoMod, or
    /// someone Discord didn't name.
    pub actor: Option<u32>,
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
    /// Opens a row's lines, by its place in the list, or closes them.
    Toggle(usize),
}

/// Audit Log, as fetched so far.
#[derive(Clone, Debug, Default)]
pub struct AuditLogPage {
    pub rows: Vec<AuditRow>,
    /// Discord may have older entries.
    pub older: bool,
    /// What Discord is asked for.
    pub asking: Option<AuditQuery>,
    pub user: Option<String>,
    pub action: Option<u16>,
    /// Who the fetched entries name as having done something, for the
    /// user filter, by id.
    pub actors: Vec<(String, AuditUser)>,
    /// The row whose lines show, by its place in the list.
    pub open: Option<usize>,
    /// Discord didn't send the newest entries.
    pub failed: bool,
    /// The names of things the fetched entries deleted, by id.
    pub deleted: HashMap<String, String>,
}

impl AuditLogPage {
    /// Waiting for Discord.
    pub fn fetching(&self) -> bool {
        self.asking.is_some()
    }

    /// Discord sent `log`, for `query`: the first page, or older entries.
    pub fn take(&mut self, query: &AuditQuery, log: AuditLog, known: &Known<'_>) {
        self.asking = None;
        self.failed = false;
        self.older = log.entries.len() >= AUDIT_PAGE;
        if query.before.is_none() {
            self.rows.clear();
            self.open = None;
        }
        let AuditLog {
            entries,
            users,
            names,
        } = log;
        for id in entries.iter().filter_map(|entry| entry.user.as_ref()) {
            if let Some(user) = users.get(id)
                && !self.actors.iter().any(|(known, _)| known == id)
            {
                self.actors.push((id.clone(), user.clone()));
            }
        }
        for entry in &entries {
            if let (AuditKind::Delete, Some(target)) = (kind(entry.action), &entry.target)
                && let Some(name) = deleted_name(entry)
            {
                self.deleted.insert(target.clone(), name);
            }
        }
        let render = Render {
            users: &users,
            actors: &self.actors,
            names: &names,
            deleted: &self.deleted,
            known,
        };
        let rows: Vec<AuditRow> = group(entries)
            .iter()
            .rev()
            .filter_map(|group| render.row(group))
            .collect();
        self.rows.extend(rows);
    }

    /// What to ask Discord for to show `user`'s and `action`'s entries
    /// from the newest, or `None` while it's busy, as Discord's client
    /// ignores a filter then.
    pub fn filter(&mut self, user: Option<String>, action: Option<u16>) -> Option<AuditQuery> {
        if self.fetching() || (user == self.user && action == self.action) {
            return None;
        }
        self.user = user;
        self.action = action;
        self.rows.clear();
        self.open = None;
        self.older = false;
        self.ask(None)
    }

    /// What to ask Discord for to show older entries.
    pub fn more(&mut self) -> Option<AuditQuery> {
        if self.fetching() || !self.older {
            return None;
        }
        let before = self.rows.last()?.id.to_string();
        self.ask(Some(before))
    }

    pub fn ask(&mut self, before: Option<String>) -> Option<AuditQuery> {
        let query = AuditQuery {
            before,
            user: self.user.clone(),
            action: self.action,
        };
        self.asking = Some(query.clone());
        Some(query)
    }

    /// Opens a row's lines, or closes them if they're open; one row's
    /// show at a time.
    pub fn toggle(&mut self, row: usize) {
        if self.open == Some(row) {
            self.open = None;
        } else if self.rows.get(row).is_some_and(|row| !row.lines.is_empty()) {
            self.open = Some(row);
        }
    }

    /// Discord didn't send what was asked.
    pub fn refused(&mut self) {
        let Some(query) = self.asking.take() else {
            return;
        };
        // Older entries that fail only stop loading, as in Discord's
        // client.
        if query.before.is_none() {
            self.failed = true;
            self.rows.clear();
        }
    }
}
