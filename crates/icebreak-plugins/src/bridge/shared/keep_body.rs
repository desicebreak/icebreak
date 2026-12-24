use super::*;

impl Shared {
    /// Keeps a large answer's body for `http.read`, and lets go of any kept
    /// longer than ten minutes.
    pub(in super::super) fn keep_body(
        &self,
        plugin: &PluginId,
        path: std::path::PathBuf,
        bytes: u64,
    ) -> u64 {
        let id = self.next_body.fetch_add(1, Ordering::Relaxed) + 1;
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        bodies.retain(|_, kept| {
            // A recording is the plugin's to send for as long as the session
            // lasts; only an answer's body goes after ten minutes.
            let fresh = kept.voice.is_some() || kept.held || kept.at.elapsed() < KEEP_BODY;
            if !fresh {
                let _ = std::fs::remove_file(&kept.path);
            }
            fresh
        });
        bodies.insert(
            id,
            KeptBody {
                plugin: plugin.clone(),
                path,
                bytes,
                at: Instant::now(),
                voice: None,
                held: false,
            },
        );
        // Over the plugin's share or the whole, the oldest unread answer goes
        // first; the one just kept stays, since its plugin is about to read it.
        loop {
            let unread = |kept: &&KeptBody| kept.voice.is_none() && !kept.held;
            let (mine, all) = bodies
                .values()
                .filter(unread)
                .fold((0, 0), |(mine, all), kept| {
                    let own = if kept.plugin == *plugin {
                        kept.bytes
                    } else {
                        0
                    };
                    (mine + own, all + kept.bytes)
                });
            if mine <= KEPT_BODIES_PLUGIN && all <= KEPT_BODIES_ALL {
                break;
            }
            let oldest = bodies
                .iter()
                .filter(|(number, kept)| **number != id && unread(kept))
                .filter(|(_, kept)| {
                    mine > KEPT_BODIES_PLUGIN && kept.plugin == *plugin || all > KEPT_BODIES_ALL
                })
                .min_by_key(|(_, kept)| kept.at)
                .map(|(number, _)| *number);
            let Some(oldest) = oldest else {
                break;
            };
            if let Some(kept) = bodies.remove(&oldest) {
                let _ = std::fs::remove_file(&kept.path);
            }
        }
        id
    }

    /// Keeps a file the person picked for `files.open`, for the session, for
    /// its plugin to read with `http.read` and send with `messages.attach`.
    pub(in super::super) fn keep_opened(
        &self,
        plugin: &PluginId,
        path: std::path::PathBuf,
        bytes: u64,
    ) -> u64 {
        let id = self.keep_body(plugin, path, bytes);
        if let Some(kept) = self
            .bodies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&id)
        {
            kept.held = true;
        }
        id
    }

    /// Keeps a recording for its plugin to read and send.
    pub(in super::super) fn keep_recording(
        &self,
        plugin: &PluginId,
        path: std::path::PathBuf,
        bytes: u64,
        voice: Option<(u64, String)>,
    ) -> u64 {
        let id = self.keep_body(plugin, path, bytes);
        if let Some(kept) = self
            .bodies
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(&id)
        {
            kept.voice = voice;
        }
        id
    }

    /// A recording of this plugin's that can go as a voice message: its file,
    /// its length in milliseconds and its waveform.
    pub(in super::super) fn recording(
        &self,
        plugin: &PluginId,
        id: u64,
    ) -> Result<(std::path::PathBuf, u64, String), String> {
        let bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = bodies
            .get(&id)
            .filter(|kept| kept.plugin == *plugin)
            .ok_or_else(|| format!("no recording of this plugin's is kept as {id}"))?;
        let (duration, waveform) = kept.voice.clone().ok_or_else(|| {
            "only an Opus recording goes as a voice message, as Discord takes one".to_owned()
        })?;
        Ok((kept.path.clone(), duration, waveform))
    }

    /// A piece of a kept body, for the plugin it is.
    pub(in super::super) fn read_body(
        &self,
        plugin: &PluginId,
        request: &icebreak_plugin_api::call::BodyRead,
    ) -> Result<(Vec<u8>, u64, bool), String> {
        use std::io::{Read, Seek, SeekFrom};
        let (path, bytes) = {
            let bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
            let kept = bodies
                .get(&request.body)
                .filter(|kept| kept.plugin == *plugin)
                .ok_or_else(|| format!("no answer is kept as body {}", request.body))?;
            (kept.path.clone(), kept.bytes)
        };
        if request.offset > bytes {
            return Err(format!("the body is {bytes} bytes, not {}", request.offset));
        }
        let length = request
            .length
            .unwrap_or(icebreak_plugin_api::call::UploadRead::MAX_PIECE)
            .min(icebreak_plugin_api::call::UploadRead::MAX_PIECE);
        let mut file = std::fs::File::open(&path).map_err(|error| error.to_string())?;
        file.seek(SeekFrom::Start(request.offset))
            .map_err(|error| error.to_string())?;
        let mut piece = Vec::new();
        file.take(u64::from(length))
            .read_to_end(&mut piece)
            .map_err(|error| error.to_string())?;
        let eof = request.offset + piece.len() as u64 >= bytes;
        Ok((piece, bytes, eof))
    }

    /// The whole of a kept body of this plugin's, for a send that attaches
    /// it: refused over `cap` before anything is read.
    pub(in super::super) fn body_bytes(
        &self,
        plugin: &PluginId,
        body: u64,
        cap: u64,
    ) -> Result<Vec<u8>, String> {
        let (path, bytes) = {
            let bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
            let kept = bodies
                .get(&body)
                .filter(|kept| kept.plugin == *plugin)
                .ok_or_else(|| format!("no answer is kept as body {body}"))?;
            (kept.path.clone(), kept.bytes)
        };
        if bytes > cap {
            return Err(format!(
                "body {body} is {bytes} bytes, and a plugin's file is at most {cap}"
            ));
        }
        std::fs::read(&path).map_err(|error| format!("body {body} can't be read: {error}"))
    }

    /// Lets a kept body go: its file is removed.
    pub(in super::super) fn release_body(&self, plugin: &PluginId, body: u64) -> bool {
        let mut bodies = self.bodies.lock().unwrap_or_else(PoisonError::into_inner);
        if bodies.get(&body).is_some_and(|kept| kept.plugin == *plugin) {
            if let Some(kept) = bodies.remove(&body) {
                let _ = std::fs::remove_file(kept.path);
            }
            return true;
        }
        false
    }

    /// Copies the registry's summary into the flags the hot paths read.
    pub(in super::super) fn publish(&self) {
        let summary = self.registry().summary();
        self.enabled.store(summary.enabled, Ordering::Relaxed);
        self.wanted.store(summary.wanted, Ordering::Relaxed);
        self.intercepts.store(summary.intercepts, Ordering::Relaxed);
        self.intercepts_edits
            .store(summary.intercepts_edits, Ordering::Relaxed);
        self.intercepts_typing
            .store(summary.intercepts_typing, Ordering::Relaxed);
        self.intercepts_uploads
            .store(summary.intercepts_uploads, Ordering::Relaxed);
        self.ranks_switcher
            .store(summary.ranks_switcher, Ordering::Relaxed);
        self.decorates.store(summary.decorates, Ordering::Relaxed);
        self.decorates_members
            .store(summary.decorates_members, Ordering::Relaxed);
        self.member_decorator_count
            .store(summary.member_decorator_count, Ordering::Relaxed);
        self.identifies.store(summary.identifies, Ordering::Relaxed);
        self.retains.store(summary.retains, Ordering::Relaxed);
        self.colours_code
            .store(summary.colours_code, Ordering::Relaxed);
    }

    /// Records that the person just asked `plugin` for something, which is
    /// what its send needs behind it.
    pub(in super::super) fn gesture(&self, plugin: &PluginId) {
        self.gestures.record(plugin, Instant::now());
    }

    /// Whether `plugin` may send now: five in any ten seconds, as §9.1 caps it.
    pub(in super::super) fn may_send(&self, plugin: &PluginId) -> bool {
        let mut sends = self.sends.lock().unwrap_or_else(PoisonError::into_inner);
        let held = sends.entry(plugin.clone()).or_default();
        let since = Instant::now() - SEND_WINDOW;
        held.retain(|at| *at > since);
        if held.len() >= SEND_LIMIT {
            return false;
        }
        held.push(Instant::now());
        true
    }

    /// Whether `plugin` may post a desktop notification now: [`NOTIFY_LIMIT`]
    /// in any [`NOTIFY_WINDOW`].
    pub(in super::super) fn may_notify(&self, plugin: &PluginId) -> bool {
        let mut alerts = self.alerts.lock().unwrap_or_else(PoisonError::into_inner);
        let held = alerts.entry(plugin.clone()).or_default();
        let since = Instant::now() - NOTIFY_WINDOW;
        held.retain(|at| *at > since);
        if held.len() >= NOTIFY_LIMIT {
            return false;
        }
        held.push(Instant::now());
        true
    }

    /// Whether the person sent a message through `plugin`'s pre-send hook
    /// recently enough for an edit, a delete or a reaction of their own
    /// message to stand behind it.
    pub(in super::super) fn sent_through(&self, plugin: &PluginId) -> bool {
        self.sent_through.path(plugin, Instant::now())
            == icebreak_plugins_store::permissions::SendPath::Gesture
    }

    /// Whether `plugin`, holding `startup.open`, may open a room now without
    /// a click: once, in the first [`STARTUP_OPEN`] of the session. Taking it
    /// uses it up.
    pub(in super::super) fn startup_open(&self, plugin: &PluginId) -> bool {
        let mut opens = self
            .startup_opens
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if opens.0.elapsed() > STARTUP_OPEN || opens.1.contains(plugin) {
            return false;
        }
        opens.1.push(plugin.clone());
        true
    }

    /// Whether a person did something recently enough for a plugin's send to
    /// stand behind it.
    pub(in super::super) fn has_gesture(&self, plugin: &PluginId) -> bool {
        self.gestures.path(plugin, Instant::now())
            == icebreak_plugins_store::permissions::SendPath::Gesture
    }

    /// Check a capability and release the registry before touching other state.
    pub(in super::super) fn require(
        &self,
        plugin: &PluginId,
        capability: Capability,
    ) -> Result<(), HostReturn> {
        let registry = self.registry();
        let permissions = match registry.entry(plugin) {
            Some(entry) => &entry.manifest.permissions,
            None => &Default::default(),
        };
        icebreak_plugins_store::permissions::check(permissions, capability).map_err(|denial| {
            HostReturn::Denied {
                reason: denial.reason().to_owned(),
            }
        })
    }

    /// The registry for reading.
    ///
    /// A poisoned lock means some thread panicked while holding it; the registry
    /// is still the last consistent state, and refusing to read it would turn one
    /// panic into a plugin system that never works again.
    pub(crate) fn registry(&self) -> RwLockReadGuard<'_, Registry> {
        self.registry.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub(in super::super) fn registry_mut(&self) -> RwLockWriteGuard<'_, Registry> {
        self.registry
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(in super::super) fn decorated(&self) -> MutexGuard<'_, decorate_cache::DecorateCache> {
        self.decorated
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// One of a plugin's own assets, by the name its manifest gives it.
    pub(in super::super) fn asset(
        &self,
        plugin: &PluginId,
        name: &str,
    ) -> Result<(icebreak_plugin_api::assets::AssetKind, Vec<u8>), String> {
        let manifest = self
            .registry()
            .entry(plugin)
            .map(|entry| entry.manifest.clone())
            .ok_or_else(|| format!("{plugin} isn't installed"))?;
        let store = self.store();
        let lock = store.lock().map_err(|error| format!("{error:#}"))?;
        let entry = lock
            .plugins
            .get(plugin)
            .ok_or_else(|| format!("{plugin} isn't installed"))?;
        store.asset(entry, &manifest, name)
    }

    /// Every asset a plugin carries, as `assets.list` answers.
    pub(in super::super) fn asset_infos(
        &self,
        plugin: &PluginId,
    ) -> Result<Vec<icebreak_plugin_api::assets::AssetInfo>, String> {
        let manifest = self
            .registry()
            .entry(plugin)
            .map(|entry| entry.manifest.clone())
            .ok_or_else(|| format!("{plugin} isn't installed"))?;
        let store = self.store();
        let lock = store.lock().map_err(|error| format!("{error:#}"))?;
        let entry = lock
            .plugins
            .get(plugin)
            .ok_or_else(|| format!("{plugin} isn't installed"))?;
        Ok(store.asset_infos(entry, &manifest))
    }

    pub(in super::super) fn statuses(&self) -> Vec<(PluginId, PluginStatus)> {
        self.registry().statuses()
    }

    /// Whether `plugin` stopped and has not started again.
    pub(super) fn is_silenced(&self, plugin: &str) -> bool {
        self.silenced
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .any(|silenced| silenced.as_str() == plugin)
    }

    /// `plugin` runs again: what it draws shows.
    pub(in super::super) fn unsilence(&self, plugin: &PluginId) {
        self.silenced
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(plugin);
    }

    pub(in super::super) fn announce(&self, notice: Notice) {
        // What a plugin that stopped still had in flight is not drawn: the
        // interface cleared it already, and drawing it again would leave a
        // dead overlay or tree on the screen with nothing to take it away.
        let stale = match &notice {
            Notice::Overlay {
                plugin,
                layer: Some(_),
            } => self.is_silenced(plugin.as_str()),
            Notice::Slot(output) => self.is_silenced(match output {
                icebreak_plugins_ui::slots::Output::SetSlot { plugin, .. }
                | icebreak_plugins_ui::slots::Output::ClearSlot { plugin, .. }
                | icebreak_plugins_ui::slots::Output::Decorate { plugin, .. }
                | icebreak_plugins_ui::slots::Output::MemberBadge { plugin, .. }
                | icebreak_plugins_ui::slots::Output::MarkPlace { plugin, .. }
                | icebreak_plugins_ui::slots::Output::ClearPlaces { plugin, .. }
                | icebreak_plugins_ui::slots::Output::Pref { plugin, .. }
                | icebreak_plugins_ui::slots::Output::MarkRow { plugin, .. }
                | icebreak_plugins_ui::slots::Output::ClearRows { plugin, .. } => plugin,
            }),
            _ => false,
        };
        if stale {
            return;
        }
        // A plugin that stops can't finish the files it held: they go as the
        // person picked them.
        if let Notice::SlotsGone(plugin) = &notice {
            self.silenced
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(plugin.clone());
            // And the sounds it replaced while it ran are Icebreak's again.
            self.runtime_sounds
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(plugin);
            for id in self.uploads().let_go(plugin) {
                (self.wake)(Notice::Attachment {
                    id,
                    name: None,
                    blocked: None,
                });
            }
        }
        (self.wake)(notice);
    }

    /// The pictures plugins handed their overlays.
    pub(in super::super) fn overlay_pictures(&self) -> std::sync::MutexGuard<'_, HeldPictures> {
        self.overlay_pictures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(in super::super) fn overlay_waiting(
        &self,
    ) -> std::sync::MutexGuard<'_, BTreeMap<PluginId, Instant>> {
        self.overlay_waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The held uploads.
    pub(in super::super) fn uploads(
        &self,
    ) -> std::sync::MutexGuard<'_, icebreak_plugins_store::uploads::Uploads> {
        self.uploads.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Holds a toast while the plugins that gate toasts answer; the id its
    /// chain runs under. At most 64 wait: the oldest goes unshown past that.
    pub(in super::super) fn hold_toast(
        &self,
        toast: super::super::session_slots::HeldToast,
    ) -> u64 {
        let id = u64::MAX - self.next_toast.fetch_add(1, Ordering::Relaxed);
        let mut toasts = self.toasts.lock().unwrap_or_else(PoisonError::into_inner);
        if toasts.len() >= 64 {
            toasts.pop_last();
        }
        toasts.insert(id, toast);
        id
    }

    /// The toast held under `id`, if the bridge holds one.
    pub(in super::super) fn take_toast(
        &self,
        id: u64,
    ) -> Option<super::super::session_slots::HeldToast> {
        self.toasts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&id)
    }

    /// Why plugins are off, when they are.
    pub(in super::super) fn off(&self) -> Option<String> {
        self.off
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the helper's program is installed beside the app.
    pub(in super::super) fn helper_installed(&self) -> bool {
        self.helper_installed
    }
}

impl Shared {
    /// The helper's process id, while it runs.
    pub(in super::super) fn helper_pid(&self) -> Option<u32> {
        match self.helper.load(Ordering::Relaxed) {
            0 => None,
            pid => Some(pid),
        }
    }

    /// Whether the helper runs without part of its OS sandbox: when a helper
    /// started this session said in its `Ready` that a part was missing (on
    /// Windows that includes the walls the parent builds, which the helper
    /// reads back from the kernel). Before a helper starts nothing is known,
    /// so nothing is claimed.
    pub(crate) fn sandbox_unavailable(&self) -> bool {
        self.sandbox.load(Ordering::Relaxed) == 2
    }

    /// Keeps what the helper said about its sandbox in its `Ready`.
    pub(in super::super) fn set_sandboxed(&self, sandboxed: bool) {
        self.sandbox
            .store(if sandboxed { 1 } else { 2 }, Ordering::Relaxed);
    }

    /// What the last helper reported about its sandbox, as plain lines, or
    /// nothing before a helper has started this session.
    pub(crate) fn sandbox_report(&self) -> String {
        self.sandbox_report
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Keeps the lines [`sandbox_report`](Self::sandbox_report) gives.
    pub(in super::super) fn set_sandbox_report(&self, report: String) {
        *self
            .sandbox_report
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = report;
    }

    /// Keeps the helper's process id, or forgets it when the process is gone.
    pub(in super::super) fn set_helper_pid(&self, pid: Option<u32>) {
        self.helper.store(pid.unwrap_or(0), Ordering::Relaxed);
    }

    /// Forgets why plugins were off, so the next trigger starts the helper again.
    pub(in super::super) fn clear_off(&self) {
        *self.off.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// The network gate, if the application installed one.
    pub(in super::super) fn gate(
        &self,
    ) -> Option<Arc<icebreak_plugins_store::network::NetworkGate>> {
        self.gate
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// What the person allows the helper right now.
    ///
    /// A poisoned lock means some thread panicked while holding it; the pair is
    /// two numbers that were consistent when they were written, and refusing to
    /// read them would turn one panic into a plugin system that never works
    /// again.
    pub(crate) fn limits(&self) -> limits::Limits {
        *self.limits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps a new pair, for the next helper's `Ready` and the page's view.
    pub(crate) fn set_limits(&self, chosen: limits::Limits) {
        *self.limits.lock().unwrap_or_else(PoisonError::into_inner) = chosen;
    }
}

/// How long after the session starts a plugin with `startup.open` may open
/// its room without a click: the account is ready by then, and the person
/// has not yet started looking around.
pub(in super::super) const STARTUP_OPEN: Duration = Duration::from_secs(60);
