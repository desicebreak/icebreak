use super::*;

impl Registry {
    /// Reads the lock file and the manifest of every installed plugin.
    ///
    /// A plugin whose manifest or module doesn't check out is left out with a
    /// warning: one broken install must not take the plugin system down with it,
    /// and the person can see the problem in the log.
    pub fn load(store: &Store) -> Registry {
        let mut registry = Registry {
            scopes: crate::scopes::Scopes::load(store.root()),
            ..Registry::default()
        };
        let lock = match store.lock() {
            Ok(lock) => lock,
            Err(error) => {
                tracing::warn!(%error, "could not read the plugin lock file");
                return registry;
            }
        };
        for (plugin, installed) in &lock.plugins {
            let manifest = match store.manifest(installed) {
                Ok(manifest) => manifest,
                Err(error) => {
                    tracing::warn!(%plugin, %error, "could not read a plugin's manifest");
                    continue;
                }
            };
            let module = match store.module(installed, &manifest) {
                Ok(module) => Some(module),
                Err(reason) => {
                    if manifest.entry.is_some() {
                        tracing::warn!(%plugin, %reason, "a plugin's module isn't usable");
                    }
                    None
                }
            };
            let enabled = installed.enabled;
            let status = if enabled {
                if module.is_some() {
                    PluginStatus::Enabled
                } else {
                    PluginStatus::Suspended {
                        reason: "its module doesn't check out".to_owned(),
                    }
                }
            } else {
                PluginStatus::Installed
            };
            registry.entries.insert(
                plugin.clone(),
                Entry {
                    subscriptions: Subscriptions::of(&manifest),
                    enabled,
                    status,
                    module,
                    manifest,
                    topics: BTreeSet::new(),
                    log: VecDeque::new(),
                },
            );
        }
        registry.recompute();
        registry
    }

    /// Turns a plugin on or off, and with it the plugins it needs.
    ///
    /// Enabling brings in everything its manifest requires and refuses the whole
    /// thing when one of those is missing or the wrong version: half a plugin's
    /// world running is worse than a sentence saying what is missing.
    ///
    /// Disabling stops the plugins that need it as well, outermost first, and
    /// answers with everything that changed: a plugin left enabled over a
    /// dependency that is off would be one running against nothing the moment it
    /// asked it anything.
    pub fn set_enabled(
        &mut self,
        plugin: &PluginId,
        on: bool,
        store: &Store,
    ) -> anyhow::Result<Vec<PluginId>> {
        if !self.entries.contains_key(plugin) {
            anyhow::bail!("{plugin} isn't installed");
        }
        let turning: Vec<PluginId> = if on {
            let nodes: Vec<GraphNode> = self.entries.values().map(node).collect();
            graph::closure(plugin, &nodes).map_err(|error| anyhow::anyhow!("{error}"))?
        } else {
            let mut off = self.dependents(plugin);
            off.push(plugin.clone());
            off
        };
        for id in &turning {
            store.set_enabled(id, on)?;
        }
        for id in &turning {
            if let Some(entry) = self.entries.get_mut(id) {
                entry.enabled = on;
                entry.status = if !on {
                    PluginStatus::Installed
                } else if entry.module.is_some() {
                    PluginStatus::Enabled
                } else {
                    PluginStatus::Suspended {
                        reason: "its module doesn't check out".to_owned(),
                    }
                };
            }
        }
        self.recompute();
        Ok(turning)
    }

    /// Records a plugin's subscription to a topic, or its leaving one.
    ///
    /// A topic is the publishing plugins' own name, so nothing checks it against
    /// a list: what is checked is the shape `plugin.publish` and
    /// `plugin.subscribe` both take, and how many topics one plugin may hold.
    pub fn subscribe(&mut self, plugin: &PluginId, topic: &str, on: bool) -> Result<bool, String> {
        if topic.is_empty() || topic.len() > limits::MAX_TOPIC_NAME_BYTES {
            return Err(format!(
                "a topic's name is 1 to {} bytes",
                limits::MAX_TOPIC_NAME_BYTES
            ));
        }
        let Some(entry) = self.entries.get_mut(plugin) else {
            return Err(format!("{plugin} isn't installed"));
        };
        if on {
            if entry.topics.len() >= limits::MAX_TOPICS && !entry.topics.contains(topic) {
                return Err(format!(
                    "{plugin} already subscribes to {} topics",
                    limits::MAX_TOPICS
                ));
            }
            entry.topics.insert(topic.to_owned());
        } else {
            entry.topics.remove(topic);
        }
        Ok(entry.topics.contains(topic))
    }

    /// The plugins that want a topic, in activation order.
    ///
    /// The publisher is left out of its own topic: a plugin that publishes what
    /// it also listens to would answer itself, and a loop of those has nothing
    /// to stop it.
    pub fn subscribers_to(&self, topic: &str, from: &PluginId) -> Vec<PluginId> {
        self.matching(|entry| &entry.manifest.id != from && entry.topics.contains(topic))
    }

    /// Whether a plugin has a module and is on, which is what a call needs of
    /// its target.
    pub fn callable(&self, plugin: &PluginId) -> bool {
        self.entries.get(plugin).is_some_and(Entry::runs)
    }

    /// Whether `caller` declares `callee`, which is the only edge a call may
    /// follow.
    ///
    /// A required dependency and an optional one both count: the manifest says
    /// the two plugins belong together in an order, which is what makes a call
    /// between them able to wait without either deadlocking.
    pub fn declares(&self, caller: &PluginId, callee: &PluginId) -> bool {
        self.entries.get(caller).is_some_and(|entry| {
            entry.manifest.dependencies.contains_key(callee)
                || entry.manifest.optional_dependencies.contains_key(callee)
        })
    }

    /// The plugins that need `plugin`, directly or through others, outermost
    /// first.
    ///
    /// Only enabled plugins are in it, because only they would run: the answer
    /// is the order to stop them in, and the reverse of it is the order to start
    /// them again once what they need is back.
    pub fn dependents(&self, plugin: &PluginId) -> Vec<PluginId> {
        let nodes: Vec<GraphNode> = self
            .entries
            .values()
            .filter(|entry| entry.enabled)
            .map(node)
            .collect();
        let Ok(layers) = graph::layers(&nodes) else {
            // A graph that can't be laid out is one `set_enabled` refuses; the
            // safest answer for a swap is that nothing may be holding on.
            return Vec::new();
        };
        // Each plugin's place in the order, so dependents can be ranked by how
        // far from the one being swapped they are.
        let mut rank: BTreeMap<&PluginId, usize> = BTreeMap::new();
        for (index, layer) in layers.iter().enumerate() {
            for id in layer {
                rank.insert(id, index);
            }
        }
        let mut needed_by: BTreeMap<&PluginId, Vec<&PluginId>> = BTreeMap::new();
        for node in &nodes {
            let edges = node.dependencies.keys().chain(
                node.optional_dependencies
                    .keys()
                    .filter(|id| nodes.iter().any(|other| other.id == **id)),
            );
            for needs in edges {
                needed_by.entry(needs).or_default().push(&node.id);
            }
        }
        let mut found: BTreeSet<&PluginId> = BTreeSet::new();
        let mut queue = VecDeque::from([plugin]);
        while let Some(id) = queue.pop_front() {
            for dependent in needed_by.get(id).into_iter().flatten() {
                if found.insert(dependent) {
                    queue.push_back(dependent);
                }
            }
        }
        let mut dependents: Vec<PluginId> = found.into_iter().cloned().collect();
        dependents.sort_by_key(|id| {
            (
                std::cmp::Reverse(rank.get(id).copied().unwrap_or(0)),
                id.clone(),
            )
        });
        dependents
    }

    /// What the hot paths need to know about every plugin at once.
    pub fn summary(&self) -> Summary {
        self.summary
    }

    /// Every installed plugin, in the order the page lists them: by id.
    pub fn listed(&self) -> Vec<Listed> {
        self.entries
            .values()
            .map(|entry| Listed {
                manifest: entry.manifest.clone(),
                enabled: entry.enabled,
                status: entry.status.clone(),
                log: entry.log.iter().cloned().collect(),
                scope: self.scopes.of(&entry.manifest.id),
            })
            .collect()
    }

    /// The plugins the person has on, in id order: what the interface draws,
    /// whether or not each has a module to run. A plugin that only recolours
    /// or hides parts has none and is still on.
    pub fn enabled_ids(&self) -> impl Iterator<Item = &PluginId> {
        self.entries
            .iter()
            .filter(|(_, entry)| entry.enabled)
            .map(|(id, _)| id)
    }

    /// A number that changes when the set of enabled plugins, or what one of
    /// them installed, changes: what the interface compares to know its
    /// overrides and slots are out of date, without reading a manifest.
    pub fn interface_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for (id, entry) in self.entries.iter().filter(|(_, entry)| entry.enabled) {
            id.as_str().hash(&mut hasher);
            entry.manifest.version.to_string().hash(&mut hasher);
            entry
                .module
                .as_ref()
                .map(|module| module.sha.as_str())
                .hash(&mut hasher);
        }
        hasher.finish()
    }

    /// One plugin's entry.
    pub fn entry(&self, plugin: &PluginId) -> Option<&Entry> {
        self.entries.get(plugin)
    }

    /// One plugin's entry, to change as the helper reports.
    pub fn entry_mut(&mut self, plugin: &PluginId) -> Option<&mut Entry> {
        self.entries.get_mut(plugin)
    }

    /// Records a plugin's new status.
    pub fn set_status(&mut self, plugin: &PluginId, status: PluginStatus) {
        if let Some(entry) = self.entries.get_mut(plugin) {
            entry.status = status;
        }
    }

    /// Keeps one of a plugin's log lines, dropping the oldest past the ring.
    pub fn note_log(&mut self, plugin: &PluginId, record: LogRecord) {
        let Some(entry) = self.entries.get_mut(plugin) else {
            return;
        };
        if entry.log.len() == LOG_RING {
            entry.log.pop_front();
        }
        entry.log.push_back(record);
    }

    /// Enabled plugins with a verified module, in dependency order.
    pub(super) fn running(&self) -> impl Iterator<Item = &Entry> {
        self.order
            .iter()
            .filter_map(|id| self.entries.get(id))
            .filter(|entry| entry.runs())
    }

    pub(super) fn matching(&self, matches: impl Fn(&Entry) -> bool) -> Vec<PluginId> {
        self.running()
            .filter(|entry| matches(entry))
            .map(|entry| entry.manifest.id.clone())
            .collect()
    }

    /// The plugins an event goes to, in activation order.
    ///
    /// This is where an event is decided: the kind has to be one the plugin
    /// subscribed to, its manifest has to hold the capability that kind needs,
    /// and its filter has to let the event through. All of it runs in the parent
    /// before anything is serialized or woken, so a plugin that asked for one
    /// room, or that reads no messages, costs the others nothing.
    pub fn subscribers(&self, event: &EventEnvelope) -> Vec<PluginId> {
        let needed = crate::permissions::event_capability(event.kind);
        let network = event.network.id();
        let place = event
            .room
            .as_deref()
            .filter(|_| self.scopes.any())
            .map(crate::scopes::Place::of_room);
        self.matching(|entry| {
            entry.subscriptions.wants(event.kind)
                && entry.manifest.works_on(network)
                && needed.is_none_or(|capability| entry.manifest.permissions.allows(capability))
                && entry.subscriptions.allows(event)
                && place
                    .as_ref()
                    .is_none_or(|place| self.scopes.allows(&entry.manifest.id, place))
        })
    }

    /// The plugins a hook runs through, in activation order.
    ///
    /// A plugin takes part when its manifest holds the capability that hook
    /// needs: intercepting a send is not something a plugin can do by accident,
    /// and the person saw it in the review dialog.
    pub fn chain(&self, hook: HookKind) -> Vec<PluginId> {
        let capability = hook.capability();
        self.matching(|entry| entry.manifest.permissions.allows(capability))
    }

    /// [`Self::chain`] for something that happens in `room`: without the
    /// plugins the person turned off where it is.
    pub fn chain_in(&self, hook: HookKind, room: &str) -> Vec<PluginId> {
        let mut chain = self.chain(hook);
        let network = crate::networks::id_of(room);
        chain.retain(|plugin| {
            self.entry(plugin)
                .is_none_or(|entry| entry.manifest.works_on(network))
        });
        if self.scopes.any() {
            let place = crate::scopes::Place::of_room(room);
            chain.retain(|plugin| self.scopes.allows(plugin, &place));
        }
        chain
    }

    /// The plugins that list the networks they work on, and which: empty when
    /// every plugin works everywhere, which is most installs.
    pub fn limits(&self) -> crate::networks::Limits {
        self.network_limits.clone()
    }

    /// Where each plugin runs.
    pub fn scopes(&self) -> &crate::scopes::Scopes {
        &self.scopes
    }

    /// Replaces where one plugin runs; true when it changed. Writing it down
    /// is the caller's, which holds the store.
    pub fn set_scope(&mut self, plugin: &PluginId, scope: crate::scopes::Scope) -> bool {
        self.scopes.set(plugin, scope)
    }

    /// The plugins that draw under messages, in the order the chain would run
    /// them: dependencies first, then by id.
    pub fn decorators(&self) -> Vec<PluginId> {
        self.matching(Entry::decorates)
    }

    /// The plugins that say how people look, in the order the chain would run
    /// them: dependencies first, then by id. The first answer with something in
    /// it is the one the parent keeps.
    ///
    /// `identity` reads people's profiles, so it needs `people.read`: a plugin
    /// that declares the trigger without the capability is never asked, which is
    /// the same rule a hook's own capability follows.
    pub fn identities(&self) -> Vec<PluginId> {
        self.matching(Entry::identifies)
    }

    /// The plugins that colour code blocks, in the order the chain would run
    /// them. A block's text is message content, so the trigger needs
    /// `messages.read` as well.
    pub fn code_colourers(&self) -> Vec<PluginId> {
        self.matching(Entry::colours_code)
    }

    /// The plugins that badge people in the member list, in the order the chain
    /// would run them.
    pub fn member_decorators(&self) -> Vec<PluginId> {
        self.matching(Entry::decorates_members)
    }

    /// How many plugins badge people in the member list, which the list compares
    /// against what it has already been told about a person.
    pub fn member_decorator_count(&self) -> usize {
        self.summary.member_decorator_count
    }

    /// Every command the enabled plugins with a module declare, in the order
    /// the plugins run.
    ///
    /// A plugin without a module can't answer one, so its commands aren't
    /// offered: the composer would send a `/` into nothing.
    pub fn commands(&self) -> Vec<(PluginId, icebreak_plugin_api::manifest::CommandDecl)> {
        self.running()
            .flat_map(|entry| {
                entry
                    .manifest
                    .commands
                    .iter()
                    .cloned()
                    .map(|command| (entry.manifest.id.clone(), command))
            })
            .collect()
    }

    pub fn statuses(&self) -> Vec<(PluginId, PluginStatus)> {
        self.entries
            .iter()
            .map(|(id, entry)| (id.clone(), entry.status.clone()))
            .collect()
    }

    /// Whether anything is enabled.
    pub fn enabled(&self) -> bool {
        self.summary.enabled
    }
}

impl Registry {
    /// Rebuilds the order and the summary after the enabled set changed.
    pub(super) fn recompute(&mut self) {
        self.network_limits = crate::networks::Limits::new(
            self.entries
                .values()
                .filter_map(|entry| {
                    let listed = entry.manifest.networks.clone()?;
                    Some((entry.manifest.id.clone(), listed))
                })
                .collect(),
        );
        let nodes: Vec<GraphNode> = self
            .entries
            .values()
            .filter(|entry| entry.enabled)
            .map(node)
            .collect();
        self.order = match graph::layers(&nodes) {
            Ok(layers) => layers.into_iter().flatten().collect(),
            Err(error) => {
                // The graph refuses a missing or incompatible dependency, which
                // enabling should have prevented. Falling back to id order keeps
                // the plugins running, in an order the person can predict.
                tracing::warn!(%error, "the enabled plugins can't be ordered by their dependencies");
                nodes.iter().map(|node| node.id.clone()).collect()
            }
        };
        let mut summary = Summary::default();
        for entry in self.entries.values().filter(|entry| entry.runs()) {
            summary.enabled = true;
            // Only the kinds this plugin may actually see: a plugin that
            // subscribed to messages without `messages.read` must not make the
            // parent serialize every message for nothing.
            summary.wanted |=
                entry.subscriptions.mask() & permitted_mask(&entry.manifest.permissions);
            summary.decorates_members |= entry.decorates_members();
            summary.member_decorator_count += usize::from(entry.decorates_members());
            summary.intercepts |= entry
                .manifest
                .permissions
                .allows(Capability::MessagesIntercept);
            summary.intercepts_edits |= entry
                .manifest
                .permissions
                .allows(HookKind::MessagePreEdit.capability());
            summary.intercepts_typing |= entry
                .manifest
                .permissions
                .allows(HookKind::TypingPreSend.capability());
            summary.intercepts_uploads |= entry
                .manifest
                .permissions
                .allows(HookKind::AttachmentPreUpload.capability());
            summary.ranks_switcher |= entry
                .manifest
                .permissions
                .allows(HookKind::SwitcherRank.capability());
            summary.decorates |= entry.decorates();
            summary.identifies |= entry.identifies();
            summary.colours_code |= entry.colours_code();
            // `messages.retain` is the whole declaration: a plugin that asks to
            // keep deleted messages keeps them by asking.
            summary.retains |= entry
                .manifest
                .permissions
                .allows(Capability::MessagesRetain);
        }
        self.summary = summary;
    }
}

/// The event kinds a manifest's capabilities let it receive, as one mask.
pub(super) fn permitted_mask(permissions: &Permissions) -> u64 {
    EventKind::ALL
        .into_iter()
        .filter(|kind| {
            crate::permissions::event_capability(*kind)
                .is_none_or(|capability| permissions.allows(capability))
        })
        .map(Subscriptions::bit)
        .fold(0, |mask, bit| mask | bit)
}

/// One plugin as the dependency graph sees it.
pub(super) fn node(entry: &Entry) -> GraphNode {
    GraphNode {
        id: entry.manifest.id.clone(),
        version: entry.manifest.version,
        dependencies: entry.manifest.dependencies.clone(),
        optional_dependencies: entry.manifest.optional_dependencies.clone(),
    }
}
