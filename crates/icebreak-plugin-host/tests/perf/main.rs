//! What the helper costs, measured on the real binary: how long it takes to
//! start, to activate a module cold and from the cache, to answer a hook, an
//! event and a decoration one at a time, and to get through a burst of a
//! thousand; and what it holds and spends while it sits idle.
//!
//! These are measurements rather than checks, so they are ignored by default and
//! print a table instead of asserting a threshold a busy machine could miss:
//!
//! ```sh
//! nix develop path:./nix --command cargo test --profile fast \
//!   -p icebreak-plugin-host --test perf -- --ignored --nocapture --test-threads 1
//! ```
//!
//! `echo.luau` and `filter.luau` are minimal fixtures that answer at once, so
//! a number for them is the helper's own overhead. `plugins/ping` is the
//! bundled sample Luau plugin, which parses what it is given as a real guest
//! does.

use std::io::{BufReader, BufWriter, Write};

use std::path::{Path, PathBuf};

use std::process::{Child, ChildStdin, Command, Stdio};

use std::sync::mpsc::{self, Receiver};

use std::thread;

use std::time::{Duration, Instant};

use icebreak_plugin_api::API_VERSION;

use icebreak_plugin_api::PluginId;

use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network};

use icebreak_plugin_api::frame::{Frame, FrameKind, read_frame, write_frame};

use icebreak_plugin_api::hook::{Draft, HookKind, HookRequest, HookSubject, TypingPending};

use icebreak_plugin_api::message::{Activation, DecorateRequest, FromHelper, ToHelper};

use serde_json::json;

mod helper;

use helper::*;

const BUDGET: Duration = Duration::from_secs(30);

const PAGES: u32 = 256;

const SAMPLES: usize = 2000;

const BURST: usize = 1000;

#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn perf_helper() {
    let mut table = Table::default();
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    println!("load average: {}", load.trim());

    // Start: spawn to Ready.
    let mut starts = Vec::new();
    for round in 0..10 {
        let started = Instant::now();
        let mut helper = Helper::start(&format!("perf-start-{round}"));
        helper.send(FrameKind::Hello, 1, &ToHelper::Hello { api: API_VERSION });
        helper.wait(|message| matches!(message, FromHelper::Ready { .. }));
        starts.push(started.elapsed());
    }
    table.row("spawn to Ready", &mut starts);

    let cache = std::env::temp_dir().join("icebreak-plugins-perf/cache");
    let _ = std::fs::remove_dir_all(&cache);

    // Activation of the plugin kit plugin: cold, then from the compile cache in a new
    // helper.
    let ping = plugin("ping");
    let ping_entry = repository().join("plugins/ping/plugin.luau");
    let mut cold = Vec::new();
    let mut warm = Vec::new();
    for round in 0..6 {
        let mut helper = Helper::start_with_cache(&cache);
        let started = Instant::now();
        helper.activate(&ping, &ping_entry);
        helper.wait(|message| matches!(message, FromHelper::Activated { .. }));
        if round == 0 {
            cold.push(started.elapsed());
        } else {
            warm.push(started.elapsed());
        }
    }
    table.row("activate ping (first)", &mut cold);
    table.row("activate ping (subsequent)", &mut warm);

    let mut helper = Helper::start_with_cache(&cache);
    helper.send(FrameKind::Hello, 1, &ToHelper::Hello { api: API_VERSION });
    helper.wait(|message| matches!(message, FromHelper::Ready { .. }));
    let echo = plugin("echo");
    let filter = plugin("filter");
    for (id, entry) in [
        (&echo, fixtures().join("echo.luau")),
        (&filter, fixtures().join("filter.luau")),
        (&ping, ping_entry),
    ] {
        helper.activate(id, &entry);
        helper.wait(|message| matches!(message, FromHelper::Activated { .. }));
    }

    // One at a time.
    for (name, chain) in [
        ("send hook, echo", vec![echo.clone()]),
        ("send hook, ping (plugin kit)", vec![ping.clone()]),
        (
            "send hook, chain of 3",
            vec![echo.clone(), filter.clone(), ping.clone()],
        ),
    ] {
        let mut times = helper.round_trips(SAMPLES, |helper, id| {
            helper.send(
                FrameKind::Request,
                id,
                &ToHelper::Hook {
                    blockers: vec![],
                    chain: chain.clone(),
                    request: a_hook(),
                },
            );
        });
        table.row(name, &mut times);
    }
    let mut times = helper.round_trips(SAMPLES, |helper, id| {
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Hook {
                blockers: vec![],
                chain: vec![echo.clone()],
                request: HookRequest {
                    hook: HookKind::TypingPreSend,
                    subject: HookSubject::Typing(TypingPending {
                        room: "room-1".into(),
                    }),
                },
            },
        );
    });
    table.row("typing hook, echo", &mut times);
    let mut times = helper.round_trips(SAMPLES, |helper, id| {
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Decorate {
                plugin: echo.clone(),
                request: a_row(id),
            },
        );
    });
    table.row("decorate, echo", &mut times);
    for (name, target) in [
        ("1 KiB event, filter", &filter),
        ("1 KiB event, ping (plugin kit)", &ping),
    ] {
        // Size the event once, outside the timed exchange. The pipe still
        // serializes the whole message and reads the helper's response.
        let mut event = an_event(1);
        let padding = 1024 - serde_json::to_vec(&event).unwrap().len();
        let body = event.payload["body"].as_str().unwrap();
        event.payload["body"] = json!(format!("{body}{}", "x".repeat(padding)));
        assert_eq!(serde_json::to_vec(&event).unwrap().len(), 1024);
        let message = ToHelper::Event {
            plugin: target.clone(),
            events: vec![event],
            topics: Vec::new(),
        };
        let mut times = helper.round_trips(SAMPLES, |helper, id| {
            helper.send(FrameKind::Request, id, &message);
        });
        table.row(name, &mut times);
    }

    // Bursts: a thousand written back to back, then every answer awaited.
    for (name, target) in [
        ("1000 events, filter", &filter),
        ("1000 events, ping (plugin kit)", &ping),
    ] {
        let per = helper.burst(BURST, |helper, id| {
            helper.send(
                FrameKind::Request,
                id,
                &ToHelper::Event {
                    plugin: target.clone(),
                    events: vec![an_event(id)],
                    topics: Vec::new(),
                },
            );
        });
        table.single(name, per);
    }
    let per = helper.burst(BURST, |helper, id| {
        helper.send(
            FrameKind::Request,
            id,
            &ToHelper::Decorate {
                plugin: echo.clone(),
                request: a_row(id),
            },
        );
    });
    table.single("1000 decorates, echo", per);

    // What the helper's own JSON costs an event: the frame decoded into its
    // type, as dispatch does, and the batch encoded again for the guest.
    {
        let frame = serde_json::to_vec(&ToHelper::Event {
            plugin: filter.clone(),
            events: vec![an_event(7)],
            topics: Vec::new(),
        })
        .expect("JSON");
        let rounds = 20_000;
        let started = Instant::now();
        for _ in 0..rounds {
            let decoded: ToHelper = serde_json::from_slice(&frame).expect("decodes");
            let ToHelper::Event { events, .. } = decoded else {
                unreachable!()
            };
            let batch = icebreak_plugin_api::guest::EventBatch {
                events,
                results: Vec::new(),
                topics: Vec::new(),
                timers: Vec::new(),
            };
            std::hint::black_box(serde_json::to_vec(&batch).expect("encodes"));
        }
        table.single("event JSON, decoded + encoded", started.elapsed() / rounds);
        // As dispatch reads one now: the two arrays kept as JSON and wrapped.
        #[derive(serde::Deserialize)]
        struct Raw<'a> {
            #[serde(borrow)]
            events: &'a serde_json::value::RawValue,
            #[serde(borrow, default)]
            topics: Option<&'a serde_json::value::RawValue>,
        }
        let started = Instant::now();
        for _ in 0..rounds {
            let raw: Raw<'_> = serde_json::from_slice(&frame).expect("decodes");
            let events = icebreak_plugin_host::backend::Events::raw(raw.events, raw.topics);
            std::hint::black_box(events.batch());
        }
        table.single("event JSON, passed through", started.elapsed() / rounds);
    }

    // Idle: what the helper holds with three plugins up and nothing to do.
    thread::sleep(Duration::from_millis(500));
    let pid = helper.child.id();
    let before = Usage::of(pid);
    thread::sleep(Duration::from_secs(5));
    let after = Usage::of(pid);
    println!(
        "helper idle 5 s, 3 plugins: rss {:.1} MiB, cpu {:.3}%, {} wakeups/s over {} threads",
        after.rss_kib as f64 / 1024.0,
        (after.cpu_ticks - before.cpu_ticks) as f64 / 5.0,
        (after.switches - before.switches) / 5,
        after.threads,
    );
    let mut names: Vec<String> = std::fs::read_dir(format!("/proc/{pid}/task"))
        .map(|tasks| {
            tasks
                .flatten()
                .map(|task| {
                    std::fs::read_to_string(task.path().join("comm"))
                        .unwrap_or_default()
                        .trim()
                        .to_owned()
                })
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    println!("helper threads: {}", names.join(", "));
    table.print();
}

/// A thousand events cost per event, and the time a single answer waits.
#[derive(Default)]
struct Table {
    rows: Vec<String>,
}

impl Table {
    fn row(&mut self, name: &str, times: &mut [Duration]) {
        times.sort();
        let at = |q: f64| times[((times.len() - 1) as f64 * q).round() as usize];
        self.rows.push(format!(
            "| {name:<32} | {:>9.1} | {:>9.1} | {:>9.1} | {:>5} |",
            micros(at(0.5)),
            micros(at(0.99)),
            micros(*times.last().unwrap()),
            times.len()
        ));
    }

    fn single(&mut self, name: &str, per: Duration) {
        self.rows.push(format!(
            "| {name:<32} | {:>9.1} | {:>9} | {:>9} | {:>5} |",
            micros(per),
            "per item",
            "",
            BURST
        ));
    }

    fn print(&self) {
        println!(
            "| {:<32} | {:>9} | {:>9} | {:>9} | {:>5} |",
            "what", "p50 µs", "p99 µs", "max µs", "n"
        );
        for row in &self.rows {
            println!("{row}");
        }
    }
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

struct Usage {
    rss_kib: u64,
    cpu_ticks: u64,
    switches: u64,
    threads: usize,
}

impl Usage {
    fn of(pid: u32) -> Usage {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let rss_kib = status
            .lines()
            .find_map(|line| line.strip_prefix("VmRSS:"))
            .and_then(|value| value.split_whitespace().next()?.parse().ok())
            .unwrap_or(0);
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
        let fields: Vec<&str> = stat
            .rsplit_once(')')
            .map(|(_, rest)| rest.split_whitespace().collect())
            .unwrap_or_default();
        let cpu_ticks = fields
            .get(11)
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
            + fields
                .get(12)
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
        let mut switches = 0;
        let mut threads = 0;
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            for task in tasks.flatten() {
                threads += 1;
                let status =
                    std::fs::read_to_string(task.path().join("status")).unwrap_or_default();
                for line in status.lines() {
                    if let Some(value) = line
                        .strip_prefix("voluntary_ctxt_switches:")
                        .or_else(|| line.strip_prefix("nonvoluntary_ctxt_switches:"))
                    {
                        switches += value.trim().parse::<u64>().unwrap_or(0);
                    }
                }
            }
        }
        Usage {
            rss_kib,
            cpu_ticks,
            switches,
            threads,
        }
    }
}

fn plugin(name: &str) -> PluginId {
    PluginId::parse(&format!("com.example.{name}")).expect("a valid plugin id")
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repository")
}

fn fixtures() -> PathBuf {
    repository().join("testing/plugins")
}

fn an_event(at: u64) -> EventEnvelope {
    EventEnvelope {
        kind: EventKind::MessageCreate,
        network: Network::new("discord"),
        at,
        room: Some("discord:123456789012345678:234567890123456789".into()),
        author: Some("345678901234567890".into()),
        own: false,
        payload: json!({
            "id": format!("{at}"),
            "body": "a message of an ordinary length, with a link https://example.com/a/b and an emoji 🙂",
            "author": { "id": "345678901234567890", "name": "Somebody", "username": "somebody" },
            "attachments": [],
            "mentions": [],
            "reply_to": null,
        }),
    }
}

fn a_hook() -> HookRequest {
    HookRequest {
        hook: HookKind::MessagePreSend,
        subject: HookSubject::Draft(Draft {
            room: "discord:123456789012345678:234567890123456789".into(),
            body: "a message of an ordinary length, about to be sent".into(),
            reply_to: None,
            attachments: Vec::new(),
            reply_ping: None,
            ..Default::default()
        }),
    }
}
