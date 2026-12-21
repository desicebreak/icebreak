//! Updating plugins, one or all, and the bulk install.

use super::*;

#[doc(hidden)]
pub trait PluginsPageUpdates {
    /// Update all: starts the plugins that have an update and ask for nothing
    /// new (their capabilities, as the row says, and the review of one that
    /// turns out to ask for a host or memory shows when its turn comes).
    fn plugins_update_all(&mut self) -> Vec<AppEffect>;
    /// Update all, or those of `only`.
    fn plugins_update_these(&mut self, only: Option<&[String]>) -> Vec<AppEffect>;
    /// Starts the next plugin Update all has, if any.
    fn plugins_update_next(&mut self);
    /// An update that needs the person's review ends Update all: what is left
    /// of it is theirs to update from the rows, and it says so.
    fn stop_updating_all(&mut self, name: &str);
    /// An update, or Update all: by what the registry says now. A copy read a
    /// minute ago or more is read again first (once, for any number of
    /// updates pressed meanwhile), and the update starts when it lands.
    fn plugins_update_fresh(&mut self, then: Then) -> Vec<AppEffect>;
    fn plugins_update_then(&mut self, then: Then) -> Vec<AppEffect>;
    /// Update: the marketplace's entry pins the commit to go to; a plugin from
    /// a URL is fetched again at its own ref, and its own source, since no
    /// registry lists it (`docs/plugins/host.md`: URL installs stay manual).
    fn plugins_update(&mut self, plugin: &str) -> Vec<AppEffect>;
    /// A selection's installs: those already installed or no longer listed
    /// are passed over with the reason, and the rest go one after another.
    fn plugins_bulk_start(&mut self, plugins: &[String], turn_on: bool) -> Vec<AppEffect>;
    /// Starts the selection's next plugin, when none of it is being read.
    fn plugins_bulk_next(&mut self);
    /// Stops what a selection has not started; once it is over, dismisses its
    /// summary.
    fn plugins_bulk_end(&mut self) -> Vec<AppEffect>;
}
impl PluginsPageUpdates for Application {
    fn plugins_update_all(&mut self) -> Vec<AppEffect> {
        self.plugins_update_these(None)
    }

    fn plugins_update_these(&mut self, only: Option<&[String]>) -> Vec<AppEffect> {
        self.plugin_page.updating = self
            .plugins_page()
            .installed
            .into_iter()
            .filter(|installed| only.is_none_or(|only| only.contains(&installed.id)))
            .filter(|installed| {
                installed
                    .update
                    .as_ref()
                    .is_some_and(|update| update.adds.is_empty())
            })
            .map(|installed| installed.id)
            .collect();
        self.plugin_page.updating.reverse();
        self.plugins_update_next();
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_update_next(&mut self) {
        while let Some(next) = self.plugin_page.updating.pop() {
            let _ = self.plugins_update(&next);
            // A plugin that couldn't start (nothing to update from) is
            // passed over; one that did is on its way.
            if matches!(
                self.plugin_page.progress.get(&next),
                Some(Progress::Fetching)
            ) {
                return;
            }
        }
    }

    fn stop_updating_all(&mut self, name: &str) {
        let left = std::mem::take(&mut self.plugin_page.updating);
        if left.is_empty() {
            return;
        }
        self.state.notice = Some(format!(
            "{name} asks for more than it had, so Update all stopped there. {} more can be \
             updated from their rows.",
            left.len()
        ));
    }

    fn plugins_update_fresh(&mut self, then: Then) -> Vec<AppEffect> {
        let stale = self.plugin_page.open
            && self.plugin_page.registry.is_some()
            && self
                .plugin_page
                .read_at
                .is_some_and(|at| at.elapsed() > CATALOG_FRESH);
        if stale && self.plugins_catalog_refresh() {
            // The row says so while the registry is read.
            if let Then::One(plugin) = &then {
                self.plugin_page
                    .progress
                    .insert(plugin.clone(), Progress::Fetching);
            }
            self.plugin_page.after_refresh.push(then);
            return vec![AppEffect::Plugin(crate::Effect::Page)];
        }
        self.plugins_update_then(then)
    }

    fn plugins_update_then(&mut self, then: Then) -> Vec<AppEffect> {
        match then {
            Then::One(plugin) => self.plugins_update(&plugin),
            Then::All => self.plugins_update_all(),
            Then::Many(plugins) => self.plugins_update_these(Some(&plugins)),
        }
    }

    fn plugins_update(&mut self, plugin: &str) -> Vec<AppEffect> {
        let installed = self
            .plugins_page()
            .installed
            .into_iter()
            .find(|installed| installed.id == plugin);
        // The registry's entry is the pin to go to for a plugin that came
        // from the marketplace, or from the repository the entry names. One
        // the person installed from a URL of their own (a fork, a branch) is
        // updated from there: an entry that happens to share its id, listed
        // after the install, doesn't take its place.
        let asked = self
            .plugin_page
            .registry
            .as_deref()
            .and_then(|registry| registry.entry(plugin))
            .filter(|entry| {
                installed
                    .as_ref()
                    .is_none_or(|installed| entry.tracks(installed))
            })
            .map(|entry| entry.url());
        let listed = asked.is_some();
        let url = match asked {
            Some(url) => url,
            None => {
                let Some(installed) = installed else {
                    return Vec::new();
                };
                if installed.source.is_empty() {
                    self.state.notice = Some(format!(
                        "{} comes from a folder, and reloads when its files change, so there is \
                         nothing to update from.",
                        installed.name
                    ));
                    return Vec::new();
                }
                let mut url = installed.source.clone();
                let named = !matches!(installed.reference.as_str(), "" | "HEAD");
                if named {
                    url.push_str("#ref=");
                    url.push_str(&installed.reference);
                }
                if !installed.path.is_empty() {
                    url.push_str(if named { "&path=" } else { "#path=" });
                    url.push_str(&installed.path);
                }
                url
            }
        };
        self.plugins_find(
            url,
            Some(Ask::Update {
                id: plugin.to_owned(),
                listed,
            }),
        );
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_bulk_start(&mut self, plugins: &[String], turn_on: bool) -> Vec<AppEffect> {
        if self
            .plugin_page
            .bulk
            .as_ref()
            .is_some_and(|run| !run.rows.iter().all(|row| bulk_done(&row.state)))
        {
            return Vec::new();
        }
        let installed: Vec<String> = self
            .plugins_page()
            .installed
            .into_iter()
            .map(|installed| installed.id)
            .collect();
        let mut run = BulkRun {
            reviewed: self.plugin_page.reviewed_catalog(),
            rows: Vec::new(),
            queue: std::collections::VecDeque::new(),
            turn_on,
        };
        for id in plugins {
            if run.rows.iter().any(|row| row.id == *id) {
                continue;
            }
            let entry = self
                .plugin_page
                .registry
                .as_deref()
                .and_then(|registry| registry.entry(id));
            let name = entry.map_or_else(|| id.clone(), |entry| entry.name.clone());
            let state = if installed.contains(id) {
                BulkState::Skipped("already installed".into())
            } else if entry.is_none() {
                BulkState::Failed("the marketplace doesn't list it any more".into())
            } else {
                run.queue.push_back(id.clone());
                BulkState::Waiting
            };
            run.rows.push(BulkRow {
                id: id.clone(),
                name,
                state,
            });
        }
        self.plugin_page.bulk = Some(run);
        self.plugins_bulk_next();
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }

    fn plugins_bulk_next(&mut self) {
        loop {
            let Some(run) = self.plugin_page.bulk.as_mut() else {
                return;
            };
            if run
                .rows
                .iter()
                .any(|row| matches!(row.state, BulkState::Fetching | BulkState::Installing))
            {
                return;
            }
            let Some(id) = run.queue.pop_front() else {
                return;
            };
            run.state(&id, BulkState::Fetching);
            let url = self
                .plugin_page
                .registry
                .as_deref()
                .and_then(|registry| registry.entry(&id))
                .map(marketplace::Entry::url);
            let Some(url) = url else {
                if let Some(run) = self.plugin_page.bulk.as_mut() {
                    run.state(&id, BulkState::Failed("the marketplace was closed".into()));
                }
                continue;
            };
            self.plugin_page.progress.remove(&id);
            self.plugins_find(url, Some(Ask::Bulk { id: id.clone() }));
            // One that couldn't even start has its reason already.
            if let Some(Progress::Failed(why)) = self.plugin_page.progress.get(&id).cloned()
                && let Some(run) = self.plugin_page.bulk.as_mut()
            {
                run.state(&id, BulkState::Failed(why));
                continue;
            }
            return;
        }
    }

    fn plugins_bulk_end(&mut self) -> Vec<AppEffect> {
        let Some(run) = self.plugin_page.bulk.as_mut() else {
            return Vec::new();
        };
        for row in &mut run.rows {
            if row.state == BulkState::Waiting {
                row.state = BulkState::Skipped("stopped before it started".into());
            }
        }
        run.queue.clear();
        if run.rows.iter().all(|row| bulk_done(&row.state)) {
            self.plugin_page.bulk = None;
        }
        vec![AppEffect::Plugin(crate::Effect::Page)]
    }
}

/// Whether a selection's row has its answer.
fn bulk_done(state: &BulkState) -> bool {
    matches!(
        state,
        BulkState::Installed | BulkState::Skipped(_) | BulkState::Failed(_)
    )
}
