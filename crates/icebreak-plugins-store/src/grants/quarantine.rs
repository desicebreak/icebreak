use super::*;

impl Grants {
    /// Reads `grants.toml`, or starts with nothing granted.
    ///
    /// A missing file is a fresh start; a file that can't be read, or isn't
    /// this shape, is moved aside as `grants.toml.invalid` and logged, so the
    /// answers it holds are still on disk for the person to look at while the
    /// app asks again. Only an unreadable directory is an error, since then
    /// nothing saved later would survive either.
    pub fn load(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let stored = match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Stored>(&text) {
                Ok(stored) if stored.version == VERSION => stored,
                Ok(stored) => {
                    quarantine(
                        &path,
                        &format!(
                            "it says version {}, and this build writes {VERSION}",
                            stored.version
                        ),
                    );
                    Stored::default()
                }
                Err(error) => {
                    quarantine(&path, &error.to_string());
                    Stored::default()
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Stored::default(),
            Err(error) => {
                return Err(error).context("could not read the plugins' grants file");
            }
        };
        Ok(Grants {
            path,
            state: RwLock::new(State {
                stored,
                runtime: BTreeMap::new(),
            }),
        })
    }

    /// Where the answers are written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// What the person has answered about `host`, or what asking would do.
    ///
    /// A host with no answer opens a dialog only while the plugin's prompts
    /// last: after [`limits::MAX_DENIALS_BEFORE_SILENCE`] refusals in one
    /// session the request is denied without a dialog, because a plugin that
    /// keeps asking is asking a person who has already said no.
    pub fn ask(&self, plugin: &PluginId, host: &HostPattern) -> Ask {
        let mut guard = self.state.write().unwrap_or_else(PoisonError::into_inner);
        // Borrowed field by field, so the stored answers are read in place
        // rather than copied for every request a plugin makes.
        let state = &mut *guard;
        let stored = state.stored.plugins.get(plugin);
        let runtime = state.runtime.entry(plugin.clone()).or_default();

        // A refusal outlives everything else about a host: an allow that was
        // added after it wins, because the mutators remove one when adding the
        // other.
        if stored.is_some_and(|held| held.denied.contains(host))
            || runtime.session.denied.contains(host)
        {
            return Ask::Denied {
                reason: format!("you refused {host} for this plugin"),
            };
        }
        if stored.is_some_and(|held| held.allowed.contains(host))
            || runtime.session.allowed.contains(host)
        {
            return Ask::Allowed;
        }
        if runtime.denials >= limits::MAX_DENIALS_BEFORE_SILENCE {
            runtime.silenced = runtime.silenced.saturating_add(1);
            return Ask::Denied {
                reason: format!(
                    "this plugin has had {} requests refused, so Icebreak no longer asks \
                     about {host} this session; turning the plugin off and on asks again",
                    runtime.denials
                ),
            };
        }
        // A dialog that has been open longer than the window is treated as
        // dismissed: the person isn't looking at it, and treating it as an
        // answer would refuse the host for good on nobody's word.
        if let Some(opened_at) = runtime.opened_at
            && opened_at.elapsed() >= Duration::from_millis(limits::CONSENT_WINDOW_MS)
        {
            runtime.open = None;
            runtime.opened_at = None;
        }
        match &runtime.open {
            Some(open) if open == host => Ask::Joined,
            Some(_) => Ask::Busy,
            None => {
                runtime.open = Some(host.clone());
                runtime.opened_at = Some(Instant::now());
                Ask::Asked
            }
        }
    }

    /// Whether `host` is refused for `plugin` now: what a body already arriving
    /// checks as it streams, so taking a host back stops an answer midway
    /// rather than at the next request.
    pub fn refused(&self, plugin: &PluginId, host: &HostPattern) -> bool {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        state
            .stored
            .plugins
            .get(plugin)
            .is_some_and(|held| held.denied.contains(host))
            || state
                .runtime
                .get(plugin)
                .is_some_and(|runtime| runtime.session.denied.contains(host))
    }

    /// Records the person's answer to a dialog and closes it.
    ///
    /// A refusal counts towards [`limits::MAX_DENIALS_BEFORE_SILENCE`], and an
    /// allow clears the count for that host by removing the refusal it
    /// contradicts. Dismissing a dialog without answering is a refusal: the
    /// plugin asked, and nobody said yes, so the question is not put again for
    /// the same host until the person allows it from the plugin's page.
    pub fn answer(
        &self,
        plugin: &PluginId,
        host: &HostPattern,
        allow: bool,
        lasts: Lasts,
    ) -> Result<()> {
        if allow {
            self.allow(plugin, host, lasts)
        } else {
            self.deny(plugin, host, lasts)?;
            let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
            let runtime = state.runtime.entry(plugin.clone()).or_default();
            runtime.denials = runtime.denials.saturating_add(1);
            Ok(())
        }
    }

    /// Allows `host` for `plugin`, and saves the file when the answer lasts.
    pub fn allow(&self, plugin: &PluginId, host: &HostPattern, lasts: Lasts) -> Result<()> {
        self.change(plugin, host, lasts, |held, session| {
            held.denied.remove(host);
            session.denied.remove(host);
            match lasts {
                Lasts::Session => {
                    session.allowed.insert(host.clone());
                }
                Lasts::Stored => {
                    held.allowed.insert(host.clone());
                }
            }
        })
    }

    /// Refuses `host` for `plugin`, and saves the file when the answer lasts.
    pub fn deny(&self, plugin: &PluginId, host: &HostPattern, lasts: Lasts) -> Result<()> {
        self.change(plugin, host, lasts, |held, session| {
            held.allowed.remove(host);
            session.allowed.remove(host);
            match lasts {
                Lasts::Session => {
                    session.denied.insert(host.clone());
                }
                Lasts::Stored => {
                    held.denied.insert(host.clone());
                }
            }
        })
    }

    /// Takes back everything known about `host`, and refuses it from now on.
    ///
    /// The refusal is for this session, so the grant is gone from the file as
    /// well and a restart asks again; until then, a request already in flight
    /// finds nothing that would let it through.
    pub fn revoke(&self, plugin: &PluginId, host: &HostPattern) -> Result<()> {
        let stored_changed = {
            let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
            {
                let runtime = state.runtime.entry(plugin.clone()).or_default();
                runtime.session.allowed.remove(host);
                runtime.session.denied.insert(host.clone());
                if runtime.open.as_ref() == Some(host) {
                    runtime.open = None;
                }
            }
            match state.stored.plugins.get_mut(plugin) {
                Some(held) => {
                    let changed = held.allowed.remove(host) | held.denied.remove(host);
                    if held.allowed.is_empty() && held.denied.is_empty() {
                        state.stored.plugins.remove(plugin);
                    }
                    changed
                }
                None => false,
            }
        };
        if stored_changed { self.save() } else { Ok(()) }
    }

    /// Every host `plugin` was allowed, for the page that lists them.
    pub fn allowed(&self, plugin: &PluginId) -> BTreeSet<HostPattern> {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        let mut hosts = state
            .stored
            .plugins
            .get(plugin)
            .map(|held| held.allowed.clone())
            .unwrap_or_default();
        if let Some(runtime) = state.runtime.get(plugin) {
            hosts.extend(runtime.session.allowed.iter().cloned());
        }
        hosts
    }

    /// How many of `plugin`'s requests were refused without a dialog, after its
    /// prompts were silenced, for the page that lists it.
    pub fn quiet_denials(&self, plugin: &PluginId) -> u32 {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        state
            .runtime
            .get(plugin)
            .map_or(0, |runtime| runtime.silenced)
    }

    /// A sentence about the requests this plugin can no longer ask about, for
    /// the page that lists it; `None` while it may still ask.
    pub fn summary(&self, plugin: &PluginId) -> Option<String> {
        let state = self.state.read().unwrap_or_else(PoisonError::into_inner);
        let runtime = state.runtime.get(plugin)?;
        if runtime.silenced == 0 {
            return None;
        }
        Some(format!(
            "{} requests were refused without asking, after {} refusals",
            runtime.silenced, runtime.denials
        ))
    }

    /// Forgets a plugin's session answers and its dialogs, for when it is
    /// turned off.
    pub fn forget(&self, plugin: &PluginId) {
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        state.runtime.remove(plugin);
    }

    /// Forgets everything about a plugin that was removed, stored answers
    /// included, and writes the file. A host allowed for one install would
    /// otherwise be allowed again, without a question, for whatever is next
    /// installed under that id.
    pub fn remove(&self, plugin: &PluginId) -> Result<()> {
        {
            let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
            state.runtime.remove(plugin);
            if state.stored.plugins.remove(plugin).is_none() {
                return Ok(());
            }
        }
        self.save()
    }

    /// Writes the file, replacing it whole.
    pub fn save(&self) -> Result<()> {
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        state.stored.version = VERSION;
        // Refusals and allows for one host contradict each other; the mutators
        // keep them apart, and this keeps a hand-edited file honest.
        state.stored.plugins.retain(|_, held| {
            held.allowed.retain(|host| !held.denied.contains(host));
            !held.allowed.is_empty() || !held.denied.is_empty()
        });
        let text = toml::to_string_pretty(&state.stored)
            .context("could not write the plugins' grants as TOML")?;
        crate::toml_file::write_atomically(&self.path, text.as_bytes())
    }

    /// Applies one answer to both views of a plugin's hosts, then saves when
    /// the answer is meant to survive.
    pub(super) fn change(
        &self,
        plugin: &PluginId,
        host: &HostPattern,
        lasts: Lasts,
        edit: impl FnOnce(&mut Held, &mut Session),
    ) -> Result<()> {
        {
            let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
            let mut held = state
                .stored
                .plugins
                .get(plugin)
                .cloned()
                .unwrap_or_default();
            let runtime = state.runtime.entry(plugin.clone()).or_default();
            edit(&mut held, &mut runtime.session);
            // An answer about a host, from a dialog or from the plugin's page,
            // ends the question about it: only one dialog per plugin is open at
            // a time, and this is what lets the next host be asked about even
            // when nobody answered the dialog itself.
            if runtime.open.as_ref() == Some(host) {
                runtime.open = None;
            }
            if held.allowed.is_empty() && held.denied.is_empty() {
                state.stored.plugins.remove(plugin);
            } else {
                state.stored.plugins.insert(plugin.clone(), held);
            }
        }
        match lasts {
            Lasts::Session => Ok(()),
            Lasts::Stored => self.save(),
        }
    }
}

/// Moves a file this build can't read out of the way, keeping its contents.
pub(super) fn quarantine(path: &Path, why: &str) {
    let aside = path.with_extension("toml.invalid");
    tracing::warn!(
        path = %path.display(),
        why,
        kept_at = %aside.display(),
        "the plugins' grants file isn't the one this build writes; starting with nothing granted"
    );
    // The rename can fail on a read-only directory; the log line has already
    // said what was wrong, and losing it is not worth failing the start.
    if let Err(error) = std::fs::rename(path, &aside) {
        tracing::warn!(why = %error, "could not move the unreadable grants file aside");
    }
}
