use super::*;

pub(super) struct Inner {
    /// `<data>/plugins/sessions`.
    pub(super) dir: PathBuf,
    /// The file stem both files share: the process and when it started.
    pub(super) stem: String,
    pub(super) state: Mutex<SessionState>,
    /// Held locked while the session runs, once there is anything to write.
    pub(super) lock: Mutex<Option<File>>,
}

/// The watch and the window must update the answer and its record together.
#[derive(Default)]
pub(super) struct SessionState {
    pub(super) record: Record,
    pub(super) flight: Option<Flight>,
    pub(super) ended: bool,
}

impl SessionState {
    /// Returns whether a recorded hang needs clearing on disk.
    pub(super) fn finish_answer(&mut self) -> bool {
        self.flight = None;
        if self.record.hung.take().is_none() {
            return false;
        }
        HUNG_SESSIONS.fetch_sub(1, Ordering::Relaxed);
        true
    }
}

impl Inner {
    pub(super) fn state(&self) -> std::sync::MutexGuard<'_, SessionState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn end(&self) {
        {
            let mut state = self.state();
            if state.ended {
                return;
            }
            state.ended = true;
            state.finish_answer();
        }
        let lock = self
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        let path = self.dir.join(format!("{}.toml", self.stem));
        // The lock is let go before its file goes: a system that won't delete
        // an open file (Windows) deletes it then.
        drop(lock);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("lock"));
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// A session let go of on purpose (the plugin system closed with the run
/// still going) ends cleanly. One dropped while a panic unwinds keeps its
/// record: that is the evidence.
impl Drop for Inner {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.end();
        }
    }
}

/// The plugin whose answer the window is handling.
pub(super) struct Flight {
    pub(super) plugin: String,
    pub(super) since: Instant,
    pub(super) thread: ThreadId,
    /// When the hang was last written, once it was.
    pub(super) written: Option<Instant>,
}

/// Held while the window handles one plugin's answer; see
/// [`Session::handling`].
pub struct Handling<'a> {
    pub(super) session: Option<&'a Session>,
}

impl Drop for Handling<'_> {
    fn drop(&mut self) {
        let Some(session) = self.session else {
            return;
        };
        if session.inner.state().finish_answer() {
            session.write();
        }
    }
}

impl Session {
    /// Starts this run's record under `plugins_dir` with the plugins on, by id
    /// and name. Nothing is written while none is on, so an Icebreak without
    /// plugins leaves no folder behind.
    pub fn begin(plugins_dir: &Path, on: BTreeMap<String, String>) -> Session {
        let started = now_ms();
        let pid = std::process::id();
        let session = Session {
            inner: Arc::new(Inner {
                dir: plugins_dir.join(SESSIONS),
                stem: format!("{pid}-{started}"),
                state: Mutex::new(SessionState {
                    record: Record {
                        version: RECORD_VERSION,
                        started,
                        pid,
                        on,
                        ..Record::default()
                    },
                    ..SessionState::default()
                }),
                lock: Mutex::new(None),
            }),
        };
        {
            let mut live = LIVE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            live.retain(|weak| weak.strong_count() > 0);
            live.push(Arc::downgrade(&session.inner));
        }
        session.write();
        session
    }

    /// What the record says now.
    pub fn record(&self) -> Record {
        self.inner.state().record.clone()
    }

    /// The record's file.
    pub fn path(&self) -> PathBuf {
        self.inner.dir.join(format!("{}.toml", self.inner.stem))
    }

    /// The plugins on now, by id and name, after anything changed them.
    pub fn set_on(&self, on: BTreeMap<String, String>) {
        self.edit(|record| record.on = on);
    }

    /// A plugin this session turned on, updated, installed, rolled back or
    /// loaded: the evidence a later start reads first after a hang or a panic.
    pub fn changed(&self, plugin: &str, name: &str, how: How) {
        self.edit(|record| {
            record.changed.push(Change {
                plugin: plugin.to_owned(),
                name: name.to_owned(),
                how,
                at: now_ms(),
            });
            let extra = record.changed.len().saturating_sub(CHANGES_KEPT);
            record.changed.drain(..extra);
        });
    }

    /// A plugin the helper reported failing.
    pub fn faulted(&self, plugin: &str, name: &str) {
        self.edit(|record| {
            record.faulted.retain(|fault| fault.plugin != plugin);
            record.faulted.push(Fault {
                plugin: plugin.to_owned(),
                name: name.to_owned(),
            });
            let extra = record.faulted.len().saturating_sub(FAULTS_KEPT);
            record.faulted.drain(..extra);
        });
    }

    /// Marks the window as handling `plugin`'s answer until the guard drops.
    /// Past [`HANG_AFTER`] the watch writes the hang down; a panic meanwhile
    /// names the plugin. Costs a lock and a clock read; nothing is written
    /// unless it hangs.
    pub fn handling(&self, plugin: &str) -> Handling<'_> {
        watch();
        let mut state = self.inner.state();
        // The outer answer is the one in flight; an answer handled inside it
        // (an effect that applies another notice) is part of it.
        if state.ended || state.flight.is_some() {
            return Handling { session: None };
        }
        state.flight = Some(Flight {
            plugin: plugin.to_owned(),
            since: Instant::now(),
            thread: std::thread::current().id(),
            written: None,
        });
        Handling {
            session: Some(self),
        }
    }

    /// This run ends cleanly: both files go, and nothing is written again.
    pub fn end(&self) {
        self.inner.end();
    }

    pub(super) fn edit(&self, change: impl FnOnce(&mut Record)) {
        {
            let mut state = self.inner.state();
            if state.ended {
                return;
            }
            let before = state.record.clone();
            change(&mut state.record);
            if state.record == before {
                return;
            }
        }
        self.write();
    }

    /// Writes the record beside its held lock file. While no plugin is on and
    /// nothing was written yet, it writes nothing.
    pub(super) fn write(&self) {
        let mut lock = self
            .inner
            .lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        // Snapshot after taking the file lock so a late watchdog write
        // cannot overwrite a more recent recovery.
        let record = {
            let state = self.inner.state();
            if state.ended {
                return;
            }
            state.record.clone()
        };
        if lock.is_none() {
            if record.on.is_empty() && record.hung.is_none() && record.panicked.is_none() {
                return;
            }
            match self.take_lock() {
                Ok(file) => *lock = Some(file),
                Err(error) => {
                    tracing::warn!(%error, "could not keep a record of this session's plugins");
                    return;
                }
            }
        }
        let Ok(text) = toml::to_string_pretty(&record) else {
            return;
        };
        let path = self.path();
        let temporary = path.with_extension("tmp");
        let written =
            std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &path));
        if let Err(error) = written {
            tracing::warn!(%error, "could not write this session's plugin record");
        }
    }

    /// Makes the folder and the lock file, and holds it locked.
    pub(super) fn take_lock(&self) -> std::io::Result<File> {
        std::fs::create_dir_all(&self.inner.dir)?;
        let path = self.path().with_extension("lock");
        let file = File::create(&path)?;
        file.try_lock().map_err(std::io::Error::other)?;
        if let (Ok(record), Ok(lock)) = (
            CString::new(self.path().into_os_string().into_encoded_bytes()),
            CString::new(path.into_os_string().into_encoded_bytes()),
        ) {
            let _ = ENDING.set((record, lock));
        }
        Ok(file)
    }
}

/// Every running session ends cleanly: Icebreak is quitting on purpose.
pub fn end_all() {
    let live: Vec<Arc<Inner>> = LIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for inner in live {
        Session { inner }.end();
    }
}

/// Whether a running session is hung on a plugin now. Safe in a signal
/// handler: one atomic load.
pub fn hung_now() -> bool {
    HUNG_SESSIONS.load(Ordering::Relaxed) != 0
}

/// The first session's record and lock file as C strings, for a signal
/// handler that deletes them when the system ends Icebreak with nothing hung.
/// Safe in a signal handler once set: one atomic load.
pub fn ending_files() -> Option<&'static (CString, CString)> {
    ENDING.get()
}

/// The newest record a session that didn't close properly left under
/// `plugins_dir`, with every dead session's files deleted. A session whose
/// lock is still held is running (another window on the same folder) and is
/// left alone, as are this process's own.
pub fn previous(plugins_dir: &Path) -> Option<Record> {
    let dir = plugins_dir.join(SESSIONS);
    let entries = std::fs::read_dir(&dir).ok()?;
    let own: BTreeSet<String> = LIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .filter_map(Weak::upgrade)
        .map(|inner| inner.stem.clone())
        .collect();
    let mut newest: Option<Record> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("toml") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if own.contains(stem) {
            continue;
        }
        let lock = path.with_extension("lock");
        if let Ok(file) = File::open(&lock)
            && file.try_lock().is_err()
        {
            // Another Icebreak holds it: running, not dead.
            continue;
        }
        let record = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| toml::from_str::<Record>(&text).ok());
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&lock);
        // A record cut off as it was written is still a session that died.
        let record = record.unwrap_or_default();
        if newest
            .as_ref()
            .is_none_or(|newest| record.started >= newest.started)
        {
            newest = Some(record);
        }
    }
    // The folder goes with the last record, so nothing stays behind.
    let _ = std::fs::remove_dir(&dir);
    newest
}

/// Notes a panic in every running session, with the plugin the panicking
/// thread was handling; the hook it replaces runs after. Called once, by the
/// program, before its window opens.
pub fn watch_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let message = match info.payload().downcast_ref::<&str>() {
                Some(words) => (*words).to_owned(),
                None => info
                    .payload()
                    .downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_default(),
            };
            let at = info
                .location()
                .map(|place| format!(" at {}:{}", place.file(), place.line()))
                .unwrap_or_default();
            noted_panic(&format!("{message}{at}"));
            before(info);
        }));
    });
}

pub(super) fn noted_panic(message: &str) {
    let thread = std::thread::current().id();
    // `try_lock` throughout: a panic inside one of these locks must not
    // deadlock in its own hook.
    let Ok(live) = LIVE.try_lock() else {
        return;
    };
    for inner in live.iter().filter_map(Weak::upgrade) {
        Session { inner }.note_panic(thread, message);
    }
}

impl Session {
    pub(super) fn note_panic(&self, thread: ThreadId, message: &str) {
        let Ok(mut state) = self.inner.state.try_lock() else {
            return;
        };
        // The first panic is the cause; a second one is usually its echo.
        if state.ended || state.record.panicked.is_some() {
            return;
        }
        let plugin = state
            .flight
            .as_ref()
            .filter(|flight| flight.thread == thread)
            .map(|flight| flight.plugin.clone());
        let name = plugin
            .as_ref()
            .and_then(|plugin| state.record.on.get(plugin).cloned())
            .unwrap_or_default();
        state.record.panicked = Some(Panicked {
            plugin,
            name,
            message: message.chars().take(PANIC_WORDS).collect(),
        });
        drop(state);
        self.write();
    }

    pub(super) fn check_hang(&self, now: Instant) {
        let mut state = self.inner.state();
        let SessionState { flight, record, .. } = &mut *state;
        let Some(flight) = flight else {
            return;
        };
        let waited = now.saturating_duration_since(flight.since);
        match flight.written {
            Some(last) if now.saturating_duration_since(last) < HANG_REWRITE => return,
            Some(_) => {}
            None if waited < HANG_AFTER => return,
            None => {
                HUNG_SESSIONS.fetch_add(1, Ordering::Relaxed);
            }
        }
        flight.written = Some(now);
        record.hung = Some(Hang {
            plugin: flight.plugin.clone(),
            name: record.on.get(&flight.plugin).cloned().unwrap_or_default(),
            seconds: waited.as_secs(),
        });
        drop(state);
        self.write();
    }
}

/// Start the shared watch on the first plugin answer. Opening Settings
/// with no plugins installed needs no thread or periodic wakeups.
pub(super) fn watch() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("plugin-safe-mode".to_owned())
            .spawn(|| {
                loop {
                    std::thread::sleep(WATCH_EVERY);
                    look_for_hangs(Instant::now());
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "could not start the watch for hung plugin answers");
        }
    });
}

pub(super) fn look_for_hangs(now: Instant) {
    let live: Vec<Arc<Inner>> = LIVE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .iter()
        .filter_map(Weak::upgrade)
        .collect();
    for inner in live {
        Session { inner }.check_hang(now);
    }
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
