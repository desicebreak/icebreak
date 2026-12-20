use super::*;

impl Source for Fixture {
    fn view(&self) -> &View {
        &self.view
    }

    fn request(&mut self, request: Request) {
        match request {
            Request::Open => {}
            Request::Close => self.view.catalog = Catalog::Unloaded,
            Request::LoadCatalog => {
                self.view.catalog = Catalog::Ready(Arc::from(self.listings.clone()));
            }
            Request::SetEnabled { plugin, enabled } => {
                if let Some(plugin) = self.plugin_mut(&plugin) {
                    plugin.enabled = enabled;
                    plugin.status = if enabled { Status::Idle } else { Status::Off };
                }
            }
            Request::Restart { plugin } => {
                if let Some(plugin) = self.plugin_mut(&plugin) {
                    plugin.enabled = true;
                    plugin.status = Status::Idle;
                }
            }
            Request::Install { plugin } => {
                if let Some(listing) = self.listings.iter().find(|listing| listing.id == plugin) {
                    self.view.find = Find::Review(Box::new(Self::review_of(listing)));
                }
            }
            Request::Find { url } => {
                self.view.find = match Self::found(&url) {
                    Ok(review) => Find::Review(Box::new(review)),
                    Err(error) => Find::Failed { url, error },
                };
            }
            Request::Confirm => {
                let Find::Review(review) = std::mem::take(&mut self.view.find) else {
                    return;
                };
                self.view.installed.retain(|plugin| plugin.id != review.id);
                self.view.installed.push(Installed {
                    id: review.id,
                    name: review.name,
                    version: review.version,
                    // The sample has no bytes for it; the page draws the initial.
                    icon: None,
                    enabled: true,
                    status: Status::Idle,
                    origin: if review.reviewed {
                        Origin::Marketplace
                    } else {
                        Origin::Url
                    },
                    source: review.source,
                    path: review.path,
                    commit: review.commit,
                    license: "MIT".into(),
                    grants: review
                        .network
                        .into_iter()
                        .map(|host| Grant {
                            host,
                            declared: true,
                            allowed: true,
                            remembered: true,
                        })
                        .collect(),
                    capabilities: review.capabilities,
                    memory_pages: review.memory_pages,
                    ..Installed::default()
                });
            }
            Request::Cancel => self.view.find = Find::Idle,
            Request::Write
            | Request::EndBulk
            | Request::SkipReview(_)
            | Request::TurnOnInstalled(_) => {}
            Request::InstallMany { plugins, turn_on } => {
                for id in plugins {
                    let Some(listing) = self.listings.iter().find(|listing| listing.id == id)
                    else {
                        continue;
                    };
                    let review = Self::review_of(listing);
                    self.view.installed.retain(|plugin| plugin.id != review.id);
                    self.view.installed.push(Installed {
                        id: review.id,
                        name: review.name,
                        version: review.version,
                        enabled: turn_on,
                        status: if turn_on { Status::Idle } else { Status::Off },
                        origin: Origin::Marketplace,
                        capabilities: review.capabilities,
                        memory_pages: review.memory_pages,
                        ..Installed::default()
                    });
                }
            }
            Request::UpdateMany { plugins } => {
                for plugin in &mut self.view.installed {
                    if plugins.contains(&plugin.id)
                        && let Some(update) = plugin.update.take_if(|update| update.adds.is_empty())
                    {
                        plugin.previous =
                            Some(std::mem::replace(&mut plugin.version, update.version));
                    }
                }
            }
            Request::Uninstall { plugin, .. } => {
                self.view
                    .installed
                    .retain(|installed| installed.id != plugin);
            }
            Request::Revoke { plugin, permission } => {
                if let Some(plugin) = self.plugin_mut(&plugin) {
                    match permission {
                        Permission::Capability(name) => {
                            plugin.capabilities.retain(|held| *held != name);
                        }
                        Permission::Host(host) => plugin.grants.retain(|grant| grant.host != host),
                    }
                }
            }
            Request::Update { plugin } => {
                if let Some(plugin) = self.plugin_mut(&plugin)
                    && let Some(update) = plugin.update.take()
                {
                    plugin.previous = Some(std::mem::replace(&mut plugin.version, update.version));
                    plugin.capabilities.extend(update.adds);
                }
            }
            Request::UpdateAll => {
                for plugin in &mut self.view.installed {
                    if let Some(update) = plugin.update.take_if(|update| update.adds.is_empty()) {
                        plugin.previous =
                            Some(std::mem::replace(&mut plugin.version, update.version));
                    }
                }
            }
            Request::RollBack { plugin } => {
                if let Some(plugin) = self.plugin_mut(&plugin)
                    && let Some(previous) = plugin.previous.take()
                {
                    let newer = std::mem::replace(&mut plugin.version, previous);
                    plugin.update = Some(Update {
                        version: newer,
                        changes: String::new(),
                        adds: Vec::new(),
                    });
                }
            }
            Request::Setting { plugin, edit } => {
                if let Some(plugin) = self.plugin_mut(&plugin) {
                    plugin.settings.edit(edit);
                }
            }
            Request::SettingWidget { .. } => {}
            // The fixture has no store to install into: what a picked file
            // becomes is the runtime's to say.
            Request::InstallFile(_) => {}
            Request::LoadFolder(folder) => {
                let name = folder
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Folder plugin".into());
                self.view.installed.push(Installed {
                    id: format!("dev.local.{}", name.to_lowercase()),
                    name,
                    version: "0.0.0".into(),
                    enabled: true,
                    status: Status::Idle,
                    origin: Origin::Folder,
                    source: folder.display().to_string(),
                    memory_pages: DEFAULT_PAGES,
                    ..Installed::default()
                });
            }
            Request::SetMemoryBudget(mib) => self.view.advanced.memory_budget = mib,
            Request::SetIdleMinutes(minutes) => self.view.advanced.idle_minutes = minutes,
            Request::TurnAllOff => {
                for plugin in &mut self.view.installed {
                    if plugin.enabled {
                        self.view.all_off.push(plugin.id.clone());
                        plugin.enabled = false;
                        plugin.status = Status::Off;
                    }
                }
            }
            Request::TurnBackOn => {
                let wanted = std::mem::take(&mut self.view.all_off);
                for plugin in &mut self.view.installed {
                    plugin.enabled = wanted.contains(&plugin.id);
                    plugin.status = if plugin.enabled {
                        Status::Idle
                    } else {
                        Status::Off
                    };
                }
            }
            // The sample looks nowhere on its own either: only a folder it is
            // handed is read.
            Request::LookForClients => {
                self.view.bring.found = Some(Arc::from(Vec::new()));
            }
            Request::ReadClientFolder(path) => match crate::bring::read_chosen(&path) {
                Ok(found) => self.view.bring.found = Some(Arc::from(vec![found])),
                Err(problem) => self.view.bring.problem = Some(problem),
            },
            Request::Bring { items, .. } => {
                let done: Vec<Brought> = items
                    .into_iter()
                    .map(|item| Brought {
                        applied: item.settings.keys().cloned().collect(),
                        id: item.id,
                        name: item.name,
                        theirs: item.theirs,
                        result: Ok(()),
                        already: false,
                        refused: Vec::new(),
                        unknown: item.unknown,
                    })
                    .collect();
                self.view.bring.run = BringRun::Done(Arc::from(done));
            }
            Request::ForgetClients => self.view.bring = BringView::default(),
        }
    }
}
