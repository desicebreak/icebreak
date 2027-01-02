//! Audit Log as fetched so far: its rows under their days, its filters and
//! older entries.

use super::*;

/// The entries fetched without a filter: see [`AuditLogPage`]'s fields.
#[derive(Clone, Debug, Default)]
pub struct Unfiltered {
    rows: Vec<Arc<AuditRow>>,
    older: bool,
    oldest: Option<String>,
}

/// Audit Log, as fetched so far.
#[derive(Clone, Debug, Default)]
pub struct AuditLogPage {
    pub rows: Vec<Arc<AuditRow>>,
    /// Discord may have older entries.
    pub older: bool,
    /// The oldest entry Discord sent, from which older ones are asked for.
    pub oldest: Option<String>,
    /// What Discord is asked for.
    pub asking: Option<AuditQuery>,
    pub user: Option<String>,
    pub action: Option<u16>,
    /// Who the fetched entries name as having done something, for the
    /// user filter, by id.
    pub actors: Vec<(String, AuditUser)>,
    /// The row whose lines show, by its id.
    pub open: Option<u64>,
    /// Discord didn't send the newest entries.
    pub failed: bool,
    /// Discord didn't send older entries: only Load More asks again.
    pub stopped: bool,
    /// The names of things the fetched entries deleted, by id.
    pub deleted: HashMap<String, String>,
    /// While a filter is on, every entry fetched without one: a filter shows those of them that match at
    /// once, and they're back once it's off.
    pub unfiltered: Option<Box<Unfiltered>>,
    /// The list's lines: `rows` under their days.
    pub items: Vec<AuditItem>,
    /// Entries a day, of `rows`, oldest first.
    pub days: Vec<AuditDay>,
    /// What the entries fetched without a filter come to.
    pub summary: AuditSummary,
}

impl AuditLogPage {
    /// Waiting for Discord.
    pub fn fetching(&self) -> bool {
        self.asking.is_some()
    }

    pub fn filtered(&self) -> bool {
        self.user.is_some() || self.action.is_some()
    }

    /// The row with an id.
    pub fn row(&self, id: u64) -> Option<&Arc<AuditRow>> {
        self.rows.iter().find(|row| row.id == id)
    }

    /// The row whose details show beside the list: the one chosen, else the
    /// newest.
    pub fn chosen(&self) -> Option<&Arc<AuditRow>> {
        self.open
            .and_then(|id| self.row(id))
            .or_else(|| self.rows.first())
    }

    /// Who did a row's entries.
    pub fn actor(&self, row: &AuditRow) -> Option<&(String, AuditUser)> {
        self.actors.get(row.actor? as usize)
    }

    /// Discord sent `log`, for `query`: the first page, or older entries.
    pub fn take(&mut self, query: &AuditQuery, log: AuditLog, known: &Known<'_>) {
        self.asking = None;
        self.failed = false;
        self.stopped = false;
        self.older = log.entries.len() >= AUDIT_PAGE;
        if query.before.is_none() {
            self.rows.clear();
        }
        let AuditLog {
            entries,
            users,
            names,
        } = log;
        if let Some(last) = entries.last() {
            self.oldest = Some(last.id.clone());
        }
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
        let rows: Vec<Arc<AuditRow>> = group(entries)
            .iter()
            .rev()
            .filter_map(|group| render.row(group).map(Arc::new))
            .collect();
        self.rows.extend(rows);
        self.arrange();
    }

    /// Puts the rows under their days and counts them, after they change.
    pub fn arrange(&mut self) {
        self.items = summary::by_day(&self.rows);
        self.days = summary::days(&self.items);
        if self.unfiltered.is_none() {
            self.summary = AuditSummary::of(&self.rows);
        }
        if self.open.is_some_and(|id| self.row(id).is_none()) {
            self.open = None;
        }
    }

    /// Shows `user`'s and `action`'s entries: those fetched at once, and
    /// gives what to ask Discord for to have them all from the newest. With
    /// no filter, what was fetched without one is back and nothing is asked.
    pub fn filter(&mut self, user: Option<String>, action: Option<u16>) -> Option<AuditQuery> {
        if user == self.user && action == self.action {
            return None;
        }
        self.user = user;
        self.action = action;
        // An answer still on its way is for the filter before.
        self.asking = None;
        self.failed = false;
        self.stopped = false;
        let all = self.unfiltered.take().unwrap_or_else(|| {
            Box::new(Unfiltered {
                rows: std::mem::take(&mut self.rows),
                older: self.older,
                oldest: self.oldest.take(),
            })
        });
        if !self.filtered() {
            let Unfiltered {
                rows,
                older,
                oldest,
            } = *all;
            (self.rows, self.older, self.oldest) = (rows, older, oldest);
            self.arrange();
            return if self.rows.is_empty() {
                self.ask(None)
            } else {
                None
            };
        }
        let by = self
            .user
            .as_ref()
            .map(|user| self.actors.iter().position(|(id, _)| id == user));
        let matching = all.rows.iter().filter(|row| {
            by.is_none_or(|by| by.is_some() && row.actor.map(|actor| actor as usize) == by)
                && self.action.is_none_or(|action| row.action == action)
        });
        self.rows = matching.cloned().collect();
        self.older = false;
        self.unfiltered = Some(all);
        self.arrange();
        self.ask(None)
    }

    /// What to ask Discord for to show older entries, or the newest again
    /// after it didn't send them.
    pub fn more(&mut self) -> Option<AuditQuery> {
        if self.fetching() {
            return None;
        }
        if self.failed {
            return self.ask(None);
        }
        if !self.older {
            return None;
        }
        let before = self.oldest.clone()?;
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
    pub fn toggle(&mut self, id: u64) {
        if self.open == Some(id) {
            self.open = None;
        } else if self.row(id).is_some_and(|row| !row.lines.is_empty()) {
            self.open = Some(id);
        }
    }

    /// Shows a row's details beside the list.
    pub fn choose(&mut self, id: u64) {
        if self.row(id).is_some() {
            self.open = Some(id);
        }
    }

    /// Discord didn't send what was asked.
    pub fn refused(&mut self) {
        let Some(query) = self.asking.take() else {
            return;
        };
        // Older entries that fail only stop loading, as in Discord's
        // client; a filter keeps the rows it found among those fetched.
        if query.before.is_none() {
            self.failed = true;
        } else {
            self.stopped = true;
        }
    }
}
