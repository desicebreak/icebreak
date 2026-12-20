//! The rules the network gate and the capability check hold to.
//!
//! Each test here is one rule, written so that removing the rule makes it fail:
//! a private address, a rebinding name, Discord's own hosts, plain HTTP, a bare
//! wildcard, a grant and its revocation, a response over its cap, the
//! concurrency limits, the one loopback port, and an event a plugin without
//! `messages.read` never sees.
//!
//! Almost all of it runs without a network. The gate's decisions are separated
//! from the socket on purpose: the resolver and the transport are traits, so a
//! test says what a name resolves to and what a server answers, and the rule
//! being tested is the gate's own. The one test that needs the outside world is
//! `#[ignore]`d.

#![cfg(feature = "plugins")]

use std::collections::{BTreeMap, VecDeque};
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream;
use icebreak_core::plugins::grants::{Ask, Grants, Lasts};
use icebreak_core::plugins::network::{
    Answer, Asking, ConnectPlan, MAX_INLINE_BODY_BYTES, NetworkGate, Outcome, Resolver, Served,
    Transport, address_problem, is_discord_host, read_cap,
};
use icebreak_core::plugins::permissions::{self, SendPath};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::PluginManifest;
use icebreak_plugin_api::call::HttpRequest;
use icebreak_plugin_api::capability::{Capability, HostPattern, Permissions};
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network, SubscriptionFilter};
use icebreak_plugin_api::limits;
use tokio::sync::Semaphore;

/// The plugin every fixture declares.
const PLUGIN: &str = "com.example.weather";

fn plugin() -> PluginId {
    PluginId::parse(PLUGIN).expect("a test id")
}

fn host(text: &str) -> HostPattern {
    HostPattern::parse(text).expect("a test host")
}

fn policy(capabilities: &[Capability], hosts: &[&str], local_port: Option<u16>) -> Permissions {
    Permissions {
        capabilities: capabilities.to_vec(),
        network: hosts.iter().map(|text| host(text)).collect(),
        local_port,
        schemes: Vec::new(),
        ..Permissions::default()
    }
}

/// The runtime the async tests run on. `fetch` needs a reactor for the system
/// resolver, and a test may be the first thing in the process to build one.
fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a test runtime")
}

/// One answer a fake server gives.
#[derive(Clone, Debug)]
struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    chunks: Vec<Option<Vec<u8>>>,
}

impl Reply {
    fn ok(chunks: &[&[u8]]) -> Self {
        Reply {
            status: 200,
            headers: Vec::new(),
            chunks: chunks.iter().map(|chunk| Some(chunk.to_vec())).collect(),
        }
    }

    fn redirect(to: &str) -> Self {
        Reply {
            status: 302,
            headers: vec![("location".to_owned(), to.to_owned())],
            chunks: Vec::new(),
        }
    }
}

/// A transport that records what it was asked to send and answers what the test
/// told it to.
///
/// It is the whole of what a real transport would do that a test needs: it
/// keeps the plans, which is how a test proves a refused request never reached
/// a socket, and it can hold a request open, which is how the concurrency limits
/// are tested without racing.
#[derive(Clone)]
struct Recorder {
    plans: Arc<Mutex<Vec<ConnectPlanRecord>>>,
    replies: Arc<Mutex<VecDeque<Reply>>>,
    started: Arc<AtomicUsize>,
    gate: Arc<Semaphore>,
    /// Run once, as the second piece of a body is handed over: what happens
    /// in the world while an answer is still arriving.
    midway: Arc<Mutex<Option<Midway>>>,
}

/// Something a test has happen while a body is arriving.
type Midway = Box<dyn FnOnce() + Send>;

impl Default for Recorder {
    fn default() -> Self {
        Recorder {
            plans: Arc::default(),
            replies: Arc::default(),
            started: Arc::default(),
            // No permits: a request waits in the transport until a test lets it
            // through, which is what makes the concurrency limits testable.
            gate: Arc::new(Semaphore::new(0)),
            midway: Arc::default(),
        }
    }
}

/// What a test remembers about one plan, without the body it may have carried.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ConnectPlanRecord {
    host: String,
    port: u16,
    path: String,
    addresses: Vec<IpAddr>,
    headers: Vec<(String, String)>,
    body_len: usize,
}

impl Recorder {
    /// A recorder that answers at once, with `replies` in that order.
    fn new(replies: Vec<Reply>) -> Self {
        let recorder = Recorder::default();
        recorder.release(1024);
        recorder.answer(replies);
        recorder
    }

    /// A recorder that holds every request until the test releases it.
    fn holding(replies: Vec<Reply>) -> Self {
        let recorder = Recorder::default();
        recorder.answer(replies);
        recorder
    }

    fn answer(&self, replies: Vec<Reply>) {
        let mut queue = self.replies.lock().unwrap_or_else(PoisonError::into_inner);
        queue.extend(replies);
    }

    /// Lets the held requests finish.
    fn release(&self, requests: usize) {
        self.gate.add_permits(requests);
    }

    fn plans(&self) -> Vec<ConnectPlanRecord> {
        self.plans
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn started(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }
}

impl Transport for Recorder {
    fn send(&self, plan: ConnectPlan) -> BoxFuture<'static, anyhow::Result<Served>> {
        let plans = Arc::clone(&self.plans);
        let replies = Arc::clone(&self.replies);
        let started = Arc::clone(&self.started);
        let gate = Arc::clone(&self.gate);
        let midway = Arc::clone(&self.midway);
        Box::pin(async move {
            started.fetch_add(1, Ordering::SeqCst);
            plans
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(ConnectPlanRecord {
                    host: plan.host.clone(),
                    port: plan.port,
                    path: plan.path.clone(),
                    addresses: plan.addresses.clone(),
                    headers: plan.headers.clone(),
                    body_len: plan.body.as_ref().map(|body| body.len()).unwrap_or(0),
                });
            let _held = gate.acquire().await;
            let reply = {
                let mut queue = replies.lock().unwrap_or_else(PoisonError::into_inner);
                match queue.len() {
                    0 => Reply::ok(&[]),
                    1 => queue.front().cloned().unwrap_or_else(|| Reply::ok(&[])),
                    _ => queue.pop_front().unwrap_or_else(|| Reply::ok(&[])),
                }
            };
            let chunks = reply
                .chunks
                .into_iter()
                .enumerate()
                .map(move |(index, chunk)| {
                    if index == 1
                        && let Some(happen) =
                            midway.lock().unwrap_or_else(PoisonError::into_inner).take()
                    {
                        happen();
                    }
                    chunk.ok_or_else(|| anyhow::anyhow!("stream interrupted"))
                });
            Ok(Served {
                status: reply.status,
                headers: reply.headers,
                url: format!("https://{}{}", plan.host, plan.path),
                body: stream::iter(chunks).boxed(),
            })
        })
    }
}

/// A resolver a test decides the answers for.
///
/// A name may be given several answers, handed out in order, which is what a
/// rebinding name is: the same question answered differently the second time.
#[derive(Clone, Default)]
struct Table {
    answers: Arc<Mutex<BTreeMap<String, VecDeque<Vec<IpAddr>>>>>,
}

impl Table {
    fn fixed(host: &str, addresses: &[&str]) -> Arc<Self> {
        let table = Table::default();
        for address in addresses {
            table.push(host, address);
        }
        Arc::new(table)
    }

    /// A table with one answer for each name it is given.
    fn of(entries: &[(&str, &[&str])]) -> Arc<Self> {
        let table = Table::default();
        for (name, addresses) in entries {
            for address in *addresses {
                table.push(name, address);
            }
        }
        Arc::new(table)
    }

    fn rebinding(host: &str, first: &str, then: &str) -> Arc<Self> {
        let table = Table::default();
        table.push(host, first);
        table.push(host, then);
        Arc::new(table)
    }

    fn push(&self, host: &str, address: &str) {
        let address: IpAddr = address.parse().expect("a test address");
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(host.to_owned())
            .or_default()
            .push_back(vec![address]);
    }
}

impl Resolver for Table {
    fn resolve(&self, host: String, _port: u16) -> BoxFuture<'static, anyhow::Result<Vec<IpAddr>>> {
        let table = self.clone();
        Box::pin(async move {
            let mut answers = table.answers.lock().unwrap_or_else(PoisonError::into_inner);
            let queue = answers
                .get_mut(&host)
                .ok_or_else(|| anyhow::anyhow!("the test gave no answer for {host}"))?;
            // The last answer stands, so a name asked about more than the test
            // listed keeps answering the same way.
            Ok(if queue.len() > 1 {
                queue.pop_front().unwrap_or_default()
            } else {
                queue.front().cloned().unwrap_or_default()
            })
        })
    }
}

/// Everything one test needs: a gate, its grants, and what the transport saw.
struct Fixture {
    gate: NetworkGate,
    grants: Arc<Grants>,
    recorder: Recorder,
    plugin: PluginId,
    _directory: tempfile::TempDir,
}

impl Fixture {
    fn build(declared: Permissions, resolver: Arc<Table>, recorder: Recorder) -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let grants = Arc::new(
            Grants::load(directory.path().join("grants.toml")).expect("a fresh grants file"),
        );
        let gate = NetworkGate::new(
            Arc::clone(&grants),
            Arc::new(recorder.clone()),
            directory.path().join("scratch"),
        )
        .with_resolver(resolver);
        let plugin = plugin();
        gate.declare(&plugin, declared);
        Fixture {
            gate,
            grants,
            recorder,
            plugin,
            _directory: directory,
        }
    }

    /// A fixture whose one transport answers `Reply::ok` with `chunks`.
    fn open(declared: Permissions, resolver: Arc<Table>) -> Self {
        Fixture::build(declared, resolver, Recorder::new(vec![Reply::ok(&[b"hi"])]))
    }

    fn fetch(&self, url: &str) -> anyhow::Result<Outcome> {
        runtime().block_on(self.gate.fetch(&self.plugin, HttpRequest::get(url), 0))
    }

    fn fetch_capped(&self, url: &str, cap: u64) -> anyhow::Result<Outcome> {
        runtime().block_on(self.gate.fetch(&self.plugin, HttpRequest::get(url), cap))
    }

    /// The answer's body, for the tests that compare bytes.
    fn done(&self, url: &str) -> Answer {
        match self.fetch(url).expect("the request should be allowed") {
            Outcome::Done(answer) => answer,
            Outcome::AwaitingConsent { host, .. } => {
                panic!("expected an answer, not a dialog about {host}")
            }
        }
    }
}

/// The text of a refusal, however it was wrapped.
fn refusal(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

/// A request to a real name, through the system's resolver and a transport that
/// sends nothing.
///
/// It is ignored because it needs DNS and the outside world, which no `cargo
/// test` a pull request runs may depend on. `.github/workflows/tests.yml` runs it
/// for the workflows started by hand, naming it with `--exact` so that renaming
/// it fails that job instead of running none, and by hand it is:
///
/// ```sh
/// nix develop path:./nix --command cargo test --profile fast -p icebreak-core \
///   --features plugins --test plugins_gate -- --ignored
/// ```
#[test]
#[ignore = "needs DNS and the outside world: run `cargo test -p icebreak-core --features plugins --test plugins_gate -- --ignored`, or the `matrix` job of .github/workflows/tests.yml"]
fn a_real_name_resolves_to_addresses_the_gate_accepts() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let grants =
        Arc::new(Grants::load(directory.path().join("grants.toml")).expect("a fresh file"));
    let recorder = Recorder::new(vec![Reply::ok(&[b"hi"])]);
    let gate = NetworkGate::new(
        grants,
        Arc::new(recorder.clone()),
        directory.path().join("scratch"),
    );
    let plugin = plugin();
    gate.declare(
        &plugin,
        policy(&[Capability::Network], &["example.com"], None),
    );
    let outcome = runtime()
        .block_on(gate.fetch(&plugin, HttpRequest::get("https://example.com/"), 0))
        .expect("example.com is public");
    assert!(matches!(outcome, Outcome::Done(_)));
    // A plan is what the transport was handed, so a list of none means this
    // checked nothing: the `for` below would pass over no address at all, which
    // is the silent pass this test exists against.
    let plans = recorder.plans();
    assert!(
        !plans.is_empty(),
        "the transport ran nothing, so no address was resolved to check"
    );
    for plan in plans {
        assert!(!plan.addresses.is_empty());
        for address in plan.addresses {
            assert_eq!(address_problem(address), None, "{address} is public");
        }
    }
}

mod grants;
mod reach;
mod refusals;
mod responses;
