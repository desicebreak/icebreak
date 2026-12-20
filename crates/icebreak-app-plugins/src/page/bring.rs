//! What the page asks of a plugin: bringing one in, finding one and the marketplace's answer.

use super::*;

#[doc(hidden)]
pub trait PluginsPageHelpers {
    fn plugins_page_answer(&mut self, request: Request) -> Vec<AppEffect>;
    /// Starts bringing the ticked plugins over: one at a time, each fetched
    /// at the commit its listing pins and checked against it, as an install
    /// from the marketplace is. The ticked list was the review.
    fn plugins_bring(&mut self, items: Vec<page::BringItem>, powerful: bool) -> Vec<AppEffect>;
    /// Takes the next plugin to bring, and fetches it, or finishes at once
    /// when it is installed already. With none left, the summary shows.
    fn plugins_bring_next(&mut self) -> Vec<AppEffect>;
    fn plugins_bring_failed(&mut self, item: page::BringItem, why: String);
    /// A plugin being brought was fetched, or wasn't: it is checked against
    /// its listing and installed, then turned on and set up, and the next
    /// one is fetched.
    fn plugins_bring_fetched(
        &mut self,
        ask: &Ask,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect>;
    /// An installed plugin being brought: turned on, and given the settings
    /// its map made of theirs, each checked by the setting's own rules. A
    /// number past a setting's range is brought to its nearest end.
    fn plugins_bring_finish(&mut self, item: page::BringItem, already: bool) -> Vec<AppEffect>;
    /// Asks the runtime to read a plugin out of its repository. The answer
    /// arrives as a notice on the application's own event path, so the window
    /// never waits on a fetch.
    ///
    /// One the marketplace asked for (`ask`) runs beside the others and keeps
    /// to its own row's progress; Add from URL (none) is the page's one fetch,
    /// and shows in the page.
    fn plugins_find(&mut self, url: String, ask: Option<Ask>);
    /// A marketplace plugin was read: it is checked against the entry that
    /// named it, and then installed or put up for review.
    fn plugins_marketplace_fetched(
        &mut self,
        ask: Ask,
        url: String,
        fetched: installing::Fetched,
        effects: &mut Vec<AppEffect>,
    );
}
impl PluginsPageHelpers for Application {
    fn plugins_page_answer(&mut self, request: Request) -> Vec<AppEffect> {
        match request {
            Request::SetEnabled { plugin, enabled } => match PluginId::parse(&plugin) {
                // The state it settles in comes back as `Effect::Plugin` with a
                // status, which redraws the row: nothing is guessed here.
                Ok(plugin) => self.dispatch(AppAction::Plugin(PluginAction::SetEnabled {
                    plugin,
                    enabled,
                })),
                Err(error) => {
                    tracing::warn!(%error, %plugin, "the plugin page asked about a name that isn't a plugin id");
                    Vec::new()
                }
            },
            Request::Restart { plugin } => self.plugins_restart(&plugin),
            // The page is open or closed. The view is a copy taken when it
            // draws, so nothing is held or sampled in between either way; the
            // marketplace is the one thing that is: it is read while the page
            // is open and dropped when it closes.
            Request::Open => self.plugins_catalog_open(),
            Request::Close => self.plugins_catalog_close(),
            Request::LoadCatalog => self.plugins_catalog_ask(true),
            Request::Install { plugin } => self.plugins_install_listed(&plugin),
            Request::Update { plugin } => self.plugins_update_fresh(Then::One(plugin)),
            Request::UpdateAll => self.plugins_update_fresh(Then::All),
            Request::UpdateMany { plugins } => self.plugins_update_fresh(Then::Many(plugins)),
            Request::InstallMany { plugins, turn_on } => self.plugins_bulk_start(&plugins, turn_on),
            Request::EndBulk => self.plugins_bulk_end(),
            Request::SkipReview(skip) => {
                self.plugin_page.skip_review = skip;
                Vec::new()
            }
            Request::TurnOnInstalled(on) => {
                self.plugin_page.turn_on_installed = on;
                Vec::new()
            }
            Request::Find { url } => {
                self.plugins_find(url, None);
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Confirm => {
                // Nothing to install: the page's Install button without a review
                // behind it, which asks for nothing rather than redrawing.
                if self.plugin_page.fetched.is_none() || self.plugin_page.confirmed {
                    return Vec::new();
                }
                // Said yes: the row says it is installing now, and the write
                // follows as `Request::Write`, once that has been drawn.
                if let Find::Review(review) = &self.plugin_page.find {
                    let name = review.name.clone();
                    if let Some(progress) = self.plugin_page.progress.get_mut(&review.id) {
                        *progress = Progress::Installing;
                    }
                    self.plugin_page.find = Find::Installing { name };
                }
                self.plugin_page.confirmed = true;
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Write => {
                if !std::mem::take(&mut self.plugin_page.confirmed) {
                    return Vec::new();
                }
                let mut effects = self.plugins_install();
                self.plugins_promote_review();
                effects.push(AppEffect::Plugin(crate::Effect::Page));
                effects
            }
            Request::Cancel => {
                self.plugin_page.updating.clear();
                if let Find::Review(review) = &self.plugin_page.find {
                    self.plugin_page.progress.remove(&review.id);
                }
                self.plugin_page.find = Find::Idle;
                self.plugin_page.fetched = None;
                self.plugin_page.confirmed = false;
                self.plugins_promote_review();
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Uninstall {
                plugin,
                delete_data,
            } => self.plugins_remove(&plugin, delete_data),
            Request::RollBack { plugin } => self.plugins_roll_back(&plugin),
            Request::InstallFile(path) => self.plugins_install_file(&path),
            // Taking something back from a plugin's page takes effect on its
            // next request, not on the next start: the gate asks every time.
            Request::Revoke { plugin, permission } => self.plugins_revoke(&plugin, &permission),
            // The development loop: a folder that reloads as its files change.
            Request::LoadFolder(path) => self.plugins_load_folder(&path),
            // A setting changed: the runtime applies it, writes it down and tells
            // a running instance, so it takes effect with no restart. The page
            // draws itself again either way, because a value the form refused
            // says why under its field.
            Request::Setting { plugin, edit } => {
                self.plugins_set_setting(&plugin, edit);
                let mut effects = vec![AppEffect::Plugin(crate::Effect::Page)];
                // Menu rows that follow its settings are built again.
                if self.plugin_menus_follow_settings(&plugin) {
                    effects.push(AppEffect::Plugin(crate::Effect::Interface));
                }
                effects
            }
            // The person used a widget a widget setting draws. It holds no value
            // to store; the plugin hears about it the way it hears about a
            // change, and draws its answer itself.
            Request::SettingWidget {
                plugin,
                key,
                id,
                value,
            } => {
                self.plugins_setting_widget(&plugin, &key, &id, &value);
                Vec::new()
            }
            // Advanced's two pickers. Each changes one number of the pair the
            // runtime holds, and the page draws itself again so it shows the
            // pair in force.
            Request::SetMemoryBudget(mib) => {
                self.plugins_set_limits(|limits| icebreak_plugin_api::limits::Limits {
                    memory_mib: mib,
                    ..limits
                })
            }
            Request::TurnAllOff => self.plugins_turn_all_off(),
            Request::TurnBackOn => self.plugins_turn_back_on(),
            Request::SetIdleMinutes(minutes) => {
                self.plugins_set_limits(|limits| icebreak_plugin_api::limits::Limits {
                    idle_minutes: minutes,
                    ..limits
                })
            }
            Request::LookForClients => {
                let found = icebreak_app_state::plugins::bring::look(
                    &icebreak_app_state::plugins::bring::Env::current(),
                );
                self.plugin_page.bring.view.problem = None;
                self.plugin_page.bring.view.found = Some(Arc::from(found));
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::ReadClientFolder(path) => {
                let bring = &mut self.plugin_page.bring.view;
                match icebreak_app_state::plugins::bring::read_chosen(&path) {
                    Ok(found) => {
                        bring.problem = None;
                        bring.found = Some(Arc::from(vec![found]));
                    }
                    Err(problem) => {
                        bring.found = None;
                        bring.problem = Some(format!("{}: {problem}.", path.display()));
                    }
                }
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
            Request::Bring { items, powerful } => self.plugins_bring(items, powerful),
            Request::ForgetClients => {
                self.plugin_page.bring = BringState::default();
                vec![AppEffect::Plugin(crate::Effect::Page)]
            }
        }
    }

    fn plugins_bring(&mut self, items: Vec<page::BringItem>, powerful: bool) -> Vec<AppEffect> {
        let reviewed = self.plugin_page.reviewed_catalog();
        let bring = &mut self.plugin_page.bring;
        if bring.current.is_some() || !bring.queue.is_empty() {
            return Vec::new();
        }
        bring.reviewed = reviewed;
        bring.total = items.len();
        bring.queue = items.into();
        bring.done.clear();
        bring.powerful = powerful;
        let mut effects = self.plugins_bring_next();
        effects.push(AppEffect::Plugin(crate::Effect::Page));
        effects
    }

    fn plugins_bring_next(&mut self) -> Vec<AppEffect> {
        let mut effects = Vec::new();
        loop {
            let Some(item) = self.plugin_page.bring.queue.pop_front() else {
                let bring = &mut self.plugin_page.bring;
                bring.current = None;
                bring.view.run = page::BringRun::Done(Arc::from(std::mem::take(&mut bring.done)));
                return effects;
            };
            let bring = &mut self.plugin_page.bring;
            bring.view.run = page::BringRun::Working {
                done: bring.total - bring.queue.len() - 1,
                total: bring.total,
                name: item.name.clone(),
            };
            let ask = Ask::Bring {
                id: item.id.clone(),
            };
            let entry = match self.plugin_page.reviewed_entry(&ask) {
                Ok((_, entry)) => entry,
                Err(why) => {
                    self.plugins_bring_failed(item, why);
                    continue;
                }
            };
            if let Some(installed) = self.plugins_page().plugin(&item.id) {
                let matches = entry.tracks(installed)
                    && installed.commit.eq_ignore_ascii_case(&entry.rev)
                    && PluginId::parse(&item.id).is_ok_and(|id| {
                        self.state
                            .plugins
                            .as_ref()
                            .is_some_and(|plugins| plugins.matches_module(&id, &entry.sha256))
                    });
                if !matches {
                    self.plugins_bring_failed(
                        item,
                        "The installed copy differs from the marketplace listing. Review it separately before turning it on.".into(),
                    );
                } else if let Err(why) = self.plugin_page.check_selection(
                    &ask,
                    entry,
                    installed.blocks,
                    &installed.capabilities,
                    installed
                        .grants
                        .iter()
                        .filter(|grant| grant.declared)
                        .map(|grant| &grant.host),
                ) {
                    self.plugins_bring_failed(item, why);
                } else {
                    effects.extend(self.plugins_bring_finish(item, true));
                }
                continue;
            }
            if self.state.plugins.is_none() {
                let why = self.plugins_unavailable("it can't be installed");
                self.plugins_bring_failed(item, why);
                continue;
            }
            let url = entry.url();
            self.plugin_page.asks.insert(url.clone(), ask);
            self.plugin_page.bring.current = Some(item);
            if let Some(plugins) = self.state.plugins.as_mut() {
                plugins.fetch(url);
            }
            return effects;
        }
    }

    fn plugins_bring_failed(&mut self, item: page::BringItem, why: String) {
        self.plugin_page.bring.done.push(page::Brought {
            id: item.id,
            name: item.name,
            theirs: item.theirs,
            result: Err(why),
            already: false,
            applied: Vec::new(),
            refused: Vec::new(),
            unknown: item.unknown,
        });
    }

    fn plugins_bring_fetched(
        &mut self,
        ask: &Ask,
        result: Result<installing::Fetched, String>,
    ) -> Vec<AppEffect> {
        let Some(item) = self
            .plugin_page
            .bring
            .current
            .take_if(|item| item.id == ask.id())
        else {
            return Vec::new();
        };
        let mut effects = Vec::new();
        let outcome = result.and_then(|fetched| {
            self.plugin_page.verified_review(ask, &fetched)?;
            let plugins = self
                .state
                .plugins
                .as_mut()
                .ok_or_else(|| "the plugin system isn't running".to_owned())?;
            plugins
                .install(&fetched.into_package())
                .map_err(|error| format!("{error:#}"))
        });
        match outcome {
            Ok(()) => effects.extend(self.plugins_bring_finish(item, false)),
            Err(why) => self.plugins_bring_failed(item, why),
        }
        effects.extend(self.plugins_bring_next());
        effects
    }

    fn plugins_bring_finish(&mut self, item: page::BringItem, already: bool) -> Vec<AppEffect> {
        let Ok(id) = PluginId::parse(&item.id) else {
            self.plugins_bring_failed(item, "its id isn't a plugin id".into());
            return Vec::new();
        };
        let (applied, refused) = match self.state.plugins.as_mut() {
            Some(plugins) => plugins.bring_settings(&id, &item.settings),
            None => (Vec::new(), Vec::new()),
        };
        let effects = self.dispatch(AppAction::Plugin(PluginAction::SetEnabled {
            plugin: id,
            enabled: true,
        }));
        self.plugin_page.bring.done.push(page::Brought {
            id: item.id,
            name: item.name,
            theirs: item.theirs,
            result: Ok(()),
            already,
            applied,
            refused,
            unknown: item.unknown,
        });
        effects
    }

    fn plugins_find(&mut self, url: String, ask: Option<Ask>) {
        let Some(ask) = ask else {
            self.plugin_page.fetched = None;
            let Some(plugins) = self.state.plugins.as_mut() else {
                self.plugin_page.find = Find::Failed {
                    url,
                    error: FetchError::Unavailable(
                        self.plugins_unavailable("no repository can be read"),
                    ),
                };
                return;
            };
            self.plugin_page.find = Find::Fetching {
                url: url.clone(),
                step: Step::Fetching,
            };
            plugins.fetch(url);
            return;
        };
        let id = ask.id().to_owned();
        // Pressed twice, or while it is already on its way.
        if matches!(
            self.plugin_page.progress.get(&id),
            Some(Progress::Fetching | Progress::Waiting | Progress::Installing)
        ) {
            return;
        }
        if self.state.plugins.is_none() {
            let why = self.plugins_unavailable("no repository can be read");
            self.plugin_page.progress.insert(id, Progress::Failed(why));
            return;
        }
        self.plugin_page.progress.insert(id, Progress::Fetching);
        self.plugin_page.asks.insert(url.clone(), ask);
        if let Some(plugins) = self.state.plugins.as_mut() {
            plugins.fetch(url);
        }
    }

    fn plugins_marketplace_fetched(
        &mut self,
        ask: Ask,
        url: String,
        fetched: installing::Fetched,
        effects: &mut Vec<AppEffect>,
    ) {
        let id = ask.id().to_owned();
        let (mut review, permissions) = match self.plugin_page.verified_review(&ask, &fetched) {
            Ok(review) => review,
            Err(error) => {
                self.plugins_fetch_failed(Some(&ask), url, FetchError::Mismatch(error));
                return;
            }
        };
        if matches!(ask, Ask::Bulk { .. }) {
            self.plugins_install_fetched(fetched, &id, effects);
            return;
        }
        let installed = self
            .plugins_page()
            .installed
            .into_iter()
            .find(|installed| installed.id == id);
        if let Some(installed) = &installed {
            review.replaces = Some(installed.version.clone());
            let adds_access = self
                .state
                .plugins
                .as_ref()
                .and_then(|plugins| plugins.permissions(&fetched.id))
                .is_none_or(|old| {
                    icebreak_app_state::plugins::powerful::expands(&old, &permissions)
                });
            // A host is reach as much as a capability is: a new one in
            // the manifest would be granted by the one click, and with
            // `messages.read` it is where messages could go. So is more
            // memory than the person agreed to.
            let adds_host = review.network.iter().any(|host| {
                !installed
                    .grants
                    .iter()
                    .any(|grant| &grant.host == host && (grant.declared || grant.allowed))
            });
            let adds_memory = review.memory_pages > installed.memory_pages;
            let adds =
                adds_access || adds_host || adds_memory || (review.blocks && !installed.blocks);
            // An update that asks for nothing the person hasn't already
            // given is one click (`docs/plugins/host.md`); one that
            // does shows its review first.
            if ask.is_update() && !adds {
                self.plugin_page
                    .progress
                    .insert(id.clone(), Progress::Installing);
                let installed_now = self.plugins_install_fetched(fetched, &id, effects);
                // Update all goes on to the next, if this one went in.
                if installed_now {
                    self.plugins_update_next();
                } else {
                    self.plugin_page.updating.clear();
                }
                return;
            }
        }
        // Advanced's switch: one that asks for nothing risky goes in on the
        // click. An update never does (what it adds is for the person to see),
        // and a repository's own address isn't reviewed by anyone.
        if self.plugin_page.skip_review
            && installed.is_none()
            && matches!(ask, Ask::Install { .. })
            && !review.risky()
        {
            self.plugins_install_fetched(fetched, &id, effects);
            return;
        }
        self.stop_updating_all(&review.name);
        self.plugin_page.progress.insert(id, Progress::Waiting);
        self.plugins_review_ready(fetched, review);
    }
}
