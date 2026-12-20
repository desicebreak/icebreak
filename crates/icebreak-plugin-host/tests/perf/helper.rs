use super::*;

pub(super) fn a_row(id: u64) -> DecorateRequest {
    DecorateRequest {
        room: "discord:123456789012345678:234567890123456789".into(),
        message: format!("message-{id}"),
        author: "345678901234567890".into(),
        body: "a message of an ordinary length, with a link https://example.com/a/b".into(),
        own: false,
        pinned: false,
        stickers: Vec::new(),
        ..Default::default()
    }
}

pub(super) struct Helper {
    pub(super) child: Child,
    pub(super) stdin: BufWriter<ChildStdin>,
    pub(super) frames: Receiver<Frame>,
    pub(super) next: u64,
}

impl Helper {
    pub(super) fn start(name: &str) -> Helper {
        let cache = std::env::temp_dir().join(format!("icebreak-plugins-perf/{name}"));
        let _ = std::fs::remove_dir_all(&cache);
        Helper::start_with_cache(&cache)
    }

    pub(super) fn start_with_cache(cache: &Path) -> Helper {
        std::fs::create_dir_all(cache).expect("a cache directory for the helper");
        // A copy of the binary can be named, so a measurement isn't of whatever
        // another build left in a shared target directory.
        let binary = std::env::var_os("ICEBREAK_PLUGINS")
            .unwrap_or_else(|| env!("CARGO_BIN_EXE_icebreak-plugins").into());
        let mut child = Command::new(binary)
            .arg("run")
            .arg("--cache")
            .arg(cache)
            // As the parent starts it: with the store named, so the OS sandbox
            // is on and its cost is in the numbers.
            .arg("--store")
            .arg(repository())
            .env_clear()
            .env("RAYON_NUM_THREADS", "2")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("the helper binary starts");
        let stdin = BufWriter::new(child.stdin.take().expect("piped"));
        let stdout = child.stdout.take().expect("piped");
        let (sender, frames) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            while let Ok(Some(frame)) = read_frame(&mut reader) {
                if sender.send(frame).is_err() {
                    return;
                }
            }
        });
        Helper {
            child,
            stdin,
            frames,
            next: 1,
        }
    }

    pub(super) fn next_id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub(super) fn send(&mut self, kind: FrameKind, id: u64, message: &ToHelper) {
        let payload = serde_json::to_vec(message).expect("a ToHelper is JSON");
        write_frame(&mut self.stdin, &Frame::new(kind, id, payload)).expect("the pipe takes it");
    }

    pub(super) fn activate(&mut self, plugin: &PluginId, entry: &Path) {
        let id = self.next_id();
        self.send(
            FrameKind::Request,
            id,
            &ToHelper::Activate {
                plugin: plugin.clone(),
                load: Some(Activation {
                    entry: entry.to_path_buf(),
                    memory_pages: PAGES,
                    state: None,
                    hooks: false,
                }),
            },
        );
    }

    pub(super) fn wait(&self, mut wanted: impl FnMut(&FromHelper) -> bool) -> (u64, FromHelper) {
        let deadline = Instant::now() + BUDGET;
        loop {
            let frame = self
                .frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("the helper answers in time");
            let message: FromHelper = serde_json::from_slice(&frame.payload).expect("a FromHelper");
            if let FromHelper::Fault { plugin, fault } = &message {
                panic!("`{plugin}` faulted: {fault:?}");
            }
            if wanted(&message) {
                return (frame.id, message);
            }
        }
    }

    /// Whether this is the answer a request is waited on for.
    pub(super) fn answers(message: &FromHelper) -> bool {
        matches!(
            message,
            FromHelper::HookDone { .. }
                | FromHelper::EventDone { .. }
                | FromHelper::Decorated { .. }
        )
    }

    pub(super) fn round_trips(
        &mut self,
        samples: usize,
        mut ask: impl FnMut(&mut Helper, u64),
    ) -> Vec<Duration> {
        // A warm-up, so the first instantiation isn't in the numbers.
        for _ in 0..50 {
            let id = self.next_id();
            ask(self, id);
            self.wait(Helper::answers);
        }
        let mut times = Vec::with_capacity(samples);
        for _ in 0..samples {
            let id = self.next_id();
            let started = Instant::now();
            ask(self, id);
            self.wait(Helper::answers);
            times.push(started.elapsed());
        }
        times
    }

    pub(super) fn burst(
        &mut self,
        count: usize,
        mut ask: impl FnMut(&mut Helper, u64),
    ) -> Duration {
        let started = Instant::now();
        for _ in 0..count {
            let id = self.next_id();
            ask(self, id);
        }
        for _ in 0..count {
            self.wait(Helper::answers);
        }
        started.elapsed() / count as u32
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What many plugins cost: 200 instances activated together (a start with a
/// catalog's worth installed and on), one message decorated by 50 plugins at
/// once, and the helper's idle cost with the 200 up. `echo.luau` answers at
/// once, so every number is the helper's own overhead per plugin.
///
/// ```sh
/// cargo test -p icebreak-plugin-host --test perf perf_many_plugins -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
pub(super) fn perf_many_plugins() {
    const MANY: usize = 200;
    const DECORATORS: usize = 50;
    const ROWS: u64 = 40;
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    println!("load average: {}", load.trim());
    let cache = std::env::temp_dir().join("icebreak-plugins-perf/many-cache");
    let _ = std::fs::remove_dir_all(&cache);
    let echo_entry = fixtures().join("echo.luau");
    let ids: Vec<PluginId> = (0..MANY)
        .map(|index| plugin(&format!("echo-{index:03}")))
        .collect();

    // Everything in: the budget takes 200 instances at 16 MiB each.
    let mut helper = Helper::start_with_cache(&cache);
    helper.send(FrameKind::Hello, 1, &ToHelper::Hello { api: API_VERSION });
    helper.wait(|message| matches!(message, FromHelper::Ready { .. }));
    helper.send(
        FrameKind::Request,
        helper.next,
        &ToHelper::Limits {
            memory_mib: 4096,
            idle_minutes: 60,
        },
    );
    for (budget, name) in [(4096u32, "4 GiB budget"), (2048, "2 GiB budget, default")] {
        let mut helper = Helper::start_with_cache(&cache);
        helper.send(FrameKind::Hello, 1, &ToHelper::Hello { api: API_VERSION });
        helper.wait(|message| matches!(message, FromHelper::Ready { .. }));
        let id = helper.next_id();
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Limits {
                memory_mib: budget,
                idle_minutes: 60,
            },
        );
        let started = Instant::now();
        for id in &ids {
            helper.activate(id, &echo_entry);
        }
        let (mut activated, mut faults, mut evicted) = (0usize, 0usize, 0usize);
        let deadline = Instant::now() + Duration::from_secs(120);
        while activated + faults < MANY {
            let frame = helper
                .frames
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("the helper keeps answering");
            let message: FromHelper = serde_json::from_slice(&frame.payload).expect("a FromHelper");
            match message {
                FromHelper::Activated { .. } => activated += 1,
                FromHelper::Fault { .. } => faults += 1,
                FromHelper::Status { .. } => evicted += 1,
                _ => {}
            }
        }
        let took = started.elapsed();
        println!(
            "activate {MANY} echo plugins, {name}: {:.0} ms total, {:.2} ms each; {activated} \
             activated, {faults} refused, {evicted} status changes",
            took.as_secs_f64() * 1000.0,
            took.as_secs_f64() * 1000.0 / MANY as f64
        );
        if budget == 4096 {
            // Idle with 200 up.
            thread::sleep(Duration::from_millis(500));
            let pid = helper.child.id();
            let before = Usage::of(pid);
            thread::sleep(Duration::from_secs(5));
            let after = Usage::of(pid);
            println!(
                "helper idle 5 s, {MANY} plugins: rss {:.1} MiB, cpu {:.3}%, {} wakeups/s over {} \
                 threads",
                after.rss_kib as f64 / 1024.0,
                (after.cpu_ticks - before.cpu_ticks) as f64 / 5.0,
                (after.switches - before.switches) / 5,
                after.threads,
            );
            // One message, decorated by 50 plugins: the round the parent asks
            // for each row that comes on screen.
            let decorators: Vec<PluginId> = ids.iter().take(DECORATORS).cloned().collect();
            let mut per_row = Vec::new();
            for row in 0..ROWS {
                let started = Instant::now();
                for plugin in &decorators {
                    let id = helper.next_id();
                    helper.send(
                        FrameKind::Request,
                        id,
                        &ToHelper::Decorate {
                            plugin: plugin.clone(),
                            request: a_row(10_000 + row),
                        },
                    );
                }
                for _ in 0..DECORATORS {
                    helper.wait(|message| matches!(message, FromHelper::Decorated { .. }));
                }
                per_row.push(started.elapsed());
            }
            per_row.sort();
            let at = |q: f64| per_row[((per_row.len() - 1) as f64 * q).round() as usize];
            println!(
                "one row decorated by {DECORATORS} plugins: p50 {:.2} ms, p99 {:.2} ms, max {:.2} \
                 ms over {ROWS} rows ({:.3} ms per plugin at p50)",
                at(0.5).as_secs_f64() * 1000.0,
                at(0.99).as_secs_f64() * 1000.0,
                per_row.last().unwrap().as_secs_f64() * 1000.0,
                at(0.5).as_secs_f64() * 1000.0 / DECORATORS as f64
            );
            // A screenful: 64 rows, 50 plugins, all at once.
            let started = Instant::now();
            let mut sent = 0usize;
            for row in 0..64u64 {
                for plugin in &decorators {
                    let id = helper.next_id();
                    helper.send(
                        FrameKind::Request,
                        id,
                        &ToHelper::Decorate {
                            plugin: plugin.clone(),
                            request: a_row(20_000 + row),
                        },
                    );
                    sent += 1;
                }
            }
            for _ in 0..sent {
                helper.wait(|message| matches!(message, FromHelper::Decorated { .. }));
            }
            println!(
                "a screenful of 64 rows by {DECORATORS} plugins ({sent} decorates): {:.0} ms",
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
    drop(helper);
}
