use super::*;

impl Detector {
    pub(super) fn new(catalog: Catalog, steam_roots: Vec<PathBuf>) -> Self {
        Self {
            seen: 0,
            catalog,
            steam: steam::Steam::default(),
            steam_roots,
            next_steam: Instant::now(),
            known: HashMap::new(),
            selection: Selection::default(),
            generation: 0,
            executables: Vec::new(),
            blocked: Vec::new(),
        }
    }

    pub(super) fn replace_catalog(&mut self, catalog: Catalog) {
        self.catalog = catalog;
        self.generation = self.generation.wrapping_add(1);
        // Steam's games are looked up again in the new catalogue.
        self.steam = steam::Steam::default();
        self.next_steam = Instant::now();
    }

    pub(super) fn set_executables(&mut self, entries: &[custom_games::CustomGame]) {
        self.executables = entries
            .iter()
            .filter(|game| !game.executable.trim().is_empty() && !game.name.trim().is_empty())
            .map(|game| {
                (
                    game.executable.trim().to_owned(),
                    Arc::new(GameInfo {
                        id: None,
                        name: game.name.trim().into(),
                    }),
                )
            })
            .collect();
        self.generation = self.generation.wrapping_add(1);
        self.selection = Selection::default();
    }

    /// The games the running programs are taken for, each by the name that
    /// would show after Playing: once each, in alphabetical order, as many as
    /// a menu lists. What the blocked list leaves out isn't one.
    pub(super) fn detected(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .known
            .values()
            .filter_map(|known| known.game.as_ref())
            .map(|game| game.name.to_string())
            .collect();
        names.sort_by_cached_key(|name| name.to_lowercase());
        names.dedup();
        names.truncate(DETECTED_MOST);
        names
    }

    /// Takes the list of what is never shown as the game played. Every
    /// process is looked at again, as for a changed list of custom games.
    pub(super) fn set_blocked(&mut self, entries: &[String]) {
        self.blocked = entries
            .iter()
            .map(|entry| entry.trim())
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect();
        self.generation = self.generation.wrapping_add(1);
        self.selection = Selection::default();
    }

    pub(super) fn scan(&mut self, now_ms: u64) -> Option<Arc<Value>> {
        if Instant::now() >= self.next_steam {
            if let Some(steam) = steam::Steam::load(&self.steam_roots, &self.catalog, &self.steam) {
                self.steam = steam;
                self.generation = self.generation.wrapping_add(1);
            }
            self.next_steam = Instant::now() + STEAM_INTERVAL;
        }
        // A table of every process for this scan only: what lasts between
        // scans is what Icebreak learned of each, in `known`.
        let mut system = System::new().ok()?;
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .without_tasks()
                // A launcher can exec() a game with the same PID/start time.
                // One executable lookup per scan avoids stale sysinfo paths.
                .with_exe(UpdateKind::Always)
                .with_user(UpdateKind::OnlyIfNotSet),
        );
        let me = sysinfo::get_current_pid()
            .ok()
            .and_then(|pid| system.process(pid))
            .and_then(|p| p.user_id())
            .cloned();
        // Fetch command lines only for new Wine processes or catalogue rules
        // that explicitly require arguments. Never read process environments.
        let arguments: Vec<_> = system
            .processes()
            .iter()
            .filter_map(|(pid, process)| {
                if me
                    .as_ref()
                    .zip(process.user_id())
                    .is_some_and(|(me, other)| me != other)
                {
                    return None;
                }
                let known = self.known.get(&pid.as_u32());
                let changed = known.is_none_or(|known| {
                    known.started != process.start_time()
                        || known.fingerprint != fingerprint(process)
                });
                // Warm scans do no name normalization or catalogue lookup for
                // unchanged processes. A new catalogue can introduce an
                // argument-dependent rule for an already running executable.
                if !changed && known.is_some_and(|known| known.generation == self.generation) {
                    return None;
                }
                let needs = is_wine(process)
                    || process
                        .exe()
                        .is_some_and(|path| self.catalog.needs_arguments(&path.to_string_lossy()));
                needs.then_some(*pid)
            })
            .collect();
        if !arguments.is_empty() {
            system.refresh_processes_specifics(
                ProcessesToUpdate::Some(&arguments),
                false,
                ProcessRefreshKind::nothing()
                    .without_tasks()
                    .with_cmd(UpdateKind::Always)
                    .with_cwd(UpdateKind::Always),
            );
        }
        self.known.retain(|pid, _| {
            system
                .process(sysinfo::Pid::from_u32(*pid))
                .is_some_and(|process| {
                    me.as_ref()
                        .zip(process.user_id())
                        .is_none_or(|(me, other)| me == other)
                })
        });
        // The processes new or changed since the last scan, and what each
        // runs: for Wine, the Windows program in its command line.
        let mut due = Vec::new();
        self.seen = system.processes().len();
        for (pid, process) in system.processes() {
            if me
                .as_ref()
                .zip(process.user_id())
                .is_some_and(|(me, other)| me != other)
            {
                continue;
            }
            let started = process.start_time();
            let fingerprint = fingerprint(process);
            let unchanged = self.known.get(&pid.as_u32()).is_some_and(|known| {
                known.started == started
                    && known.fingerprint == fingerprint
                    && known.generation == self.generation
            });
            if unchanged {
                continue;
            }
            let wine = is_wine(process);
            let path = if wine {
                wine_executable(process.cmd())
            } else {
                process.exe().map(|p| p.to_string_lossy().into_owned())
            };
            due.push((*pid, started, fingerprint, wine, path));
        }
        // One read of the catalogue for all the names it has rules for.
        let windows = cfg!(target_os = "windows");
        self.catalog
            .prepare(due.iter().filter_map(|(_, _, _, wine, path)| {
                path.as_deref()
                    .filter(|path| !ignored(path))
                    .map(|path| (path, *wine || windows))
            }));
        for (pid, started, fingerprint, wine, path) in due {
            let Some(process) = system.process(pid) else {
                continue;
            };
            let game = path.and_then(|path| {
                let game = custom_match(&self.executables, &path, wine || windows).or_else(|| {
                    if ignored(&path) {
                        return None;
                    }
                    self.catalog
                        .matches(&path, process.cmd(), wine || windows)
                        .or_else(|| self.steam.matches(&path))
                        .or_else(|| {
                            let cwd = process.cwd().filter(|_| wine)?;
                            self.steam.matches(&cwd.to_string_lossy())
                        })
                });
                // What the device never shows isn't a game, whatever matched.
                game.filter(|game| {
                    !blocked_match(&self.blocked, &path, &game.name, wine || windows)
                })
            });
            self.known.insert(
                pid.as_u32(),
                Known {
                    started,
                    fingerprint,
                    game,
                    generation: self.generation,
                },
            );
        }
        self.selection.update(
            self.known.iter().filter_map(|(&pid, known)| {
                known.game.as_ref().map(|game| Found {
                    identity: Identity {
                        pid,
                        started: known.started,
                    },
                    game: game.clone(),
                })
            }),
            now_ms,
        )
    }
}

/// A standalone diagnostic used to measure real scans, without a Discord
/// connection, CPU sampling, background sleeps or printing the process list.
#[derive(Serialize)]
pub struct Measurement {
    pub rules: usize,
    pub processes: usize,
    pub samples: usize,
    pub cold_scan_ms: f64,
    pub warm_mean_ms: f64,
    pub warm_p95_ms: f64,
    /// The heap in use before the catalogue loads and after the scans, as
    /// glibc counts it.
    pub heap_before_kib: Option<u64>,
    pub heap_after_kib: Option<u64>,
}

pub(super) fn heap_kib() -> Option<u64> {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        // SAFETY: mallinfo2 only reads the allocator's counters.
        let info = unsafe { libc::mallinfo2() };
        Some(((info.uordblks + info.hblkhd) / 1024) as u64)
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    {
        None
    }
}

pub fn measure(path: &Path, samples: usize) -> Result<Measurement> {
    anyhow::ensure!(
        (1..=1000).contains(&samples),
        "samples must be between 1 and 1000"
    );
    let heap_before_kib = heap_kib();
    let catalog = Catalog::read(path)?;
    let rules = catalog.rule_count();
    let mut detector = Detector::new(catalog, steam::roots());
    let started = Instant::now();
    detector.scan(crate::service::now_ms());
    let cold_scan_ms = started.elapsed().as_secs_f64() * 1000.;
    let mut timings = Vec::with_capacity(samples);
    for _ in 0..samples {
        let started = Instant::now();
        detector.scan(crate::service::now_ms());
        timings.push(started.elapsed().as_secs_f64() * 1000.);
    }
    timings.sort_by(f64::total_cmp);
    Ok(Measurement {
        rules,
        processes: detector.seen,
        samples,
        cold_scan_ms,
        warm_mean_ms: timings.iter().sum::<f64>() / samples as f64,
        warm_p95_ms: timings[(samples * 95 / 100).min(samples - 1)],
        heap_before_kib,
        heap_after_kib: heap_kib(),
    })
}
