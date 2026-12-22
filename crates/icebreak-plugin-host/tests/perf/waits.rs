//! What a plugin that does ordinary work costs: how long a person waits for it,
//! and how that holds up as it keeps more and as other plugins run beside it.

use super::*;
use icebreak_plugin_api::call::CommandInvocation;

const HISTORY: usize = 20_000;

fn line(what: &str, times: &mut [Duration]) {
    times.sort();
    let at = |q: f64| micros(times[((times.len() - 1) as f64 * q).round() as usize]);
    println!(
        "ROW\t{what}\t{:.1}\t{:.1}\t{:.1}\t{:.1}",
        at(0.5),
        at(0.99),
        at(0.999),
        at(1.0)
    );
}

fn anonymous_mib(pid: u32) -> f64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("RssAnon"))
        .unwrap();
    let kib: f64 = line.split_whitespace().nth(1).unwrap().parse().unwrap();
    kib / 1024.0
}

/// What a helper's threads have run for, which another process's load on the
/// machine doesn't add its waiting to.
fn cpu(pid: u32) -> Duration {
    let tasks = std::fs::read_dir(format!("/proc/{pid}/task")).unwrap();
    let ran = tasks.flatten().filter_map(|task| {
        let line = std::fs::read_to_string(task.path().join("schedstat")).ok()?;
        line.split_whitespace().next()?.parse::<u64>().ok()
    });
    Duration::from_nanos(ran.sum())
}

struct Rig {
    helper: Helper,
    cpu: bool,
}

impl Rig {
    fn new() -> Rig {
        let mut helper = Helper::start("waits");
        helper.send(FrameKind::Hello, 1, &ToHelper::Hello { api: API_VERSION });
        helper.wait(|message| matches!(message, FromHelper::Ready { .. }));
        Rig {
            helper,
            cpu: std::env::var_os("ICEBREAK_CPU").is_some(),
        }
    }

    fn activate(&mut self, name: &str, entry: &Path, hooks: bool) -> (PluginId, Duration) {
        let id = plugin(name);
        let before = self.cpu.then(|| cpu(self.helper.child.id()));
        let request = self.helper.next_id();
        let started = Instant::now();
        let load = Some(Activation {
            entry: entry.to_path_buf(),
            memory_pages: 1024,
            state: None,
            hooks,
        });
        let message = ToHelper::Activate {
            plugin: id.clone(),
            load,
        };
        self.helper.send(FrameKind::Request, request, &message);
        self.helper
            .wait(|message| matches!(message, FromHelper::Activated { .. }));
        let took = match before {
            Some(before) => cpu(self.helper.child.id()) - before,
            None => started.elapsed(),
        };
        (id, took)
    }

    /// One call's cost: wall-clock, or the helper's CPU time with
    /// `ICEBREAK_CPU` set.
    fn time(&mut self, message: &ToHelper) -> Duration {
        let id = self.helper.next_id();
        let pid = self.helper.child.id();
        let before = self.cpu.then(|| cpu(pid));
        let started = Instant::now();
        self.helper.send(FrameKind::Request, id, message);
        self.helper.wait(|message| {
            Helper::answers(message) || matches!(message, FromHelper::CommandDone { .. })
        });
        let took = started.elapsed();
        let Some(before) = before else {
            return took;
        };
        // The worker files its answer, then puts the call away.
        thread::sleep(Duration::from_micros(100));
        cpu(pid) - before
    }

    fn times(&mut self, count: usize, message: &ToHelper) -> Vec<Duration> {
        for _ in 0..200 {
            self.time(message);
        }
        (0..count).map(|_| self.time(message)).collect()
    }
}

fn hook(chain: &PluginId, body: &str) -> ToHelper {
    let mut request = a_hook();
    if let HookSubject::Draft(draft) = &mut request.subject {
        draft.body = body.into();
    }
    ToHelper::Hook {
        blockers: vec![],
        chain: vec![chain.clone()],
        request,
    }
}

fn command(plugin: &PluginId, name: &str) -> ToHelper {
    ToHelper::Command {
        plugin: plugin.clone(),
        command: CommandInvocation {
            name: name.into(),
            options: Default::default(),
            room: None,
        },
    }
}

#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn perf_waits() {
    let work_js = repository().join("testing/plugins/work.js");
    let extras_js = repository().join("plugins/extras/plugin.js");
    let mut starts: Vec<_> = (0..20)
        .map(|_| Rig::new().activate("work", &work_js, true).1)
        .collect();
    line("activate", &mut starts);

    let mut rig = Rig::new();
    let (work, _) = rig.activate("work", &work_js, true);
    let plain = hook(&work, "a message of an ordinary length, about to be sent");
    let link = hook(
        &work,
        "look at https://example.com/watch?v=abc&utm_source=share&si=1234 and https://example.org/a",
    );
    line("send, plain", &mut rig.times(3000, &plain));
    line("send, link cleaned", &mut rig.times(3000, &link));
    let mut at = 0;
    let mut event = |count: usize| {
        let events = (0..count)
            .map(|_| {
                at += 1;
                an_event(at)
            })
            .collect();
        ToHelper::Event {
            plugin: work.clone(),
            events,
            topics: Vec::new(),
        }
    };
    let mut times: Vec<_> = (0..3000).map(|_| rig.time(&event(1))).collect();
    line("event", &mut times);
    line(
        "click, 100-row panel",
        &mut rig.times(500, &command(&work, "panel")),
    );

    // The heap growing is when an engine that collects all at once pauses.
    let mut growing: Vec<_> = (0..HISTORY).map(|_| rig.time(&event(1))).collect();
    line("growing to 20k: event", &mut growing);
    let (mut sends, mut events, mut clicks) = (Vec::new(), Vec::new(), Vec::new());
    for round in 0..10_000 {
        events.push(rig.time(&event(1)));
        sends.push(rig.time(&link));
        if round % 20 == 0 {
            clicks.push(rig.time(&command(&work, "panel")));
        }
    }
    line("20k kept: event", &mut events);
    line("20k kept: send", &mut sends);
    line("20k kept: click", &mut clicks);
    println!(
        "MIB\t20k messages kept\t{:.1}",
        anonymous_mib(rig.helper.child.id())
    );

    // A click on one plugin while another is 15 ms into its own work.
    let mut rig = Rig::new();
    let (one, _) = rig.activate("one", &work_js, false);
    let (other, _) = rig.activate("other", &work_js, false);
    let mut clicks = Vec::new();
    for _ in 0..100 {
        let busy = rig.helper.next_id();
        rig.helper
            .send(FrameKind::Request, busy, &command(&other, "spin"));
        thread::sleep(Duration::from_millis(3));
        let id = rig.helper.next_id();
        let started = Instant::now();
        rig.helper
            .send(FrameKind::Request, id, &command(&one, "panel"));
        let mut left = 2;
        while left > 0 {
            let (answered, _) = rig
                .helper
                .wait(|message| matches!(message, FromHelper::CommandDone { .. }));
            if answered == id {
                clicks.push(started.elapsed());
            }
            left -= 1;
        }
    }
    line("click while another is busy", &mut clicks);

    for count in [10, 50] {
        let mut rig = Rig::new();
        for index in 0..count {
            rig.activate(&format!("many-{index}"), &extras_js, false);
        }
        thread::sleep(Duration::from_millis(500));
        println!(
            "MIB\t{count} small plugins\t{:.2}",
            anonymous_mib(rig.helper.child.id())
        );
    }
}

/// How long each bundled plugin takes to come up, or each script named in
/// `ICEBREAK_ENTRIES`, separated by colons. Nothing here answers a host call, so
/// one whose `activate` makes a call, as `pointer-pal` does, shows that wait.
#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn perf_activate() {
    let entries: Vec<PathBuf> = match std::env::var("ICEBREAK_ENTRIES") {
        Ok(named) => named.split(':').map(PathBuf::from).collect(),
        Err(_) => ["ping", "extras", "socket-echo"]
            .map(|name| repository().join("plugins").join(name).join("plugin.js"))
            .into(),
    };
    for entry in &entries {
        let mut starts: Vec<_> = (0..20)
            .map(|_| Rig::new().activate("one", entry, true).1)
            .collect();
        let name = entry.parent().and_then(Path::file_name).unwrap();
        line(&name.to_string_lossy(), &mut starts);
    }
}
