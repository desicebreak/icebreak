//! The plugin runtime: QuickJS VMs, memory limits, deadlines and host calls.
//!
//! `host` builds this with [`JsBackend::new`]; the scheduler drives it through
//! [`Backend`] and knows nothing else about it.
//!
//! Every active plugin has a VM of its own ([`vm::Instance`]), which costs some
//! memory and is what keeps a click on one plugin from waiting while another
//! works. Dropping an instance frees its VM at once.

mod answer;
mod heap;
pub(crate) mod host;
pub(crate) mod kept;
pub(crate) mod settle;
mod stop;
#[cfg(test)]
mod tests;
mod vm;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};

use serde::Serialize;

use icebreak_plugin_api::call::{CommandInvocation, CommandOutcome};
use icebreak_plugin_api::event::{EventEnvelope, TopicEvent};
use icebreak_plugin_api::guest::{ActivatePayload, CallResult, DeactivatePayload};
use icebreak_plugin_api::hook::{HookOutcome, HookRequest};
use icebreak_plugin_api::limits::{MAX_HANDOFF_BYTES, MAX_MODULE_BYTES, MAX_PAYLOAD_BYTES};
use icebreak_plugin_api::message::{Fault, FaultKind, FromHelper};
use icebreak_plugin_api::{API_VERSION, PluginId};

use self::answer::{bad_module, cut, encode, not_loaded, read_answer, summarize};
use self::vm::Instance;
use crate::backend::{Backend, CancelToken, Events, LoadSpec, Waits};

pub(crate) use self::vm::check_syntax;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What `ib_event` is given when only answers arrived.
#[derive(Serialize)]
struct Batch<'a, R> {
    events: &'a [EventEnvelope],
    results: R,
    #[serde(skip_serializing_if = "<[TopicEvent]>::is_empty")]
    topics: &'a [TopicEvent],
}
struct Loaded {
    spec: LoadSpec,
    source: Arc<str>,
    exports: HashSet<String>,
    channel: Arc<host::Channel>,
    instance: Option<Instance>,
    state: Option<String>,
    held: Arc<AtomicUsize>,
}

type Live = Arc<Mutex<HashMap<PluginId, Arc<AtomicBool>>>>;

/// The QuickJS implementation of [`Backend`].
pub struct JsBackend {
    outbox: mpsc::Sender<FromHelper>,
    loaded: Mutex<HashMap<PluginId, Arc<Mutex<Loaded>>>>,
    live: Live,
    held: Mutex<HashMap<PluginId, Arc<AtomicUsize>>>,
    waits: Mutex<Option<Waits>>,
    settle: settle::Settle,
}

/// Why `activate` said no: it answered `false`, or an object with an `error`.
fn refusal(answer: Option<&str>) -> Option<String> {
    match serde_json::from_str(answer?).ok()? {
        serde_json::Value::Bool(false) => Some(String::new()),
        value => Some(format!(": {}", value.get("error")?.as_str()?)),
    }
}

impl Loaded {
    fn drop_instance(&mut self, live: &Live) {
        self.instance = None;
        lock(live).remove(&self.spec.plugin);
    }

    fn ensure(&mut self, live: &Live) -> Result<(), Fault> {
        if self.instance.is_some() {
            return Ok(());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        lock(live).insert(self.spec.plugin.clone(), Arc::clone(&cancel));
        let made = Instance::new(
            &self.spec,
            &self.source,
            Some(&self.channel),
            &self.held,
            cancel,
        );
        match made {
            Ok(instance) => self.instance = Some(instance),
            Err(fault) => {
                self.drop_instance(live);
                return Err(fault);
            }
        }
        if !self.exports.contains("ib_activate") {
            return Ok(());
        }
        let payload = encode(&ActivatePayload {
            api: API_VERSION,
            plugin: self.spec.plugin.clone(),
            state: self.state.clone(),
        })?;
        let refused = match self.call("ib_activate", &payload, live) {
            Ok(answer) => refusal(answer.as_deref()),
            Err(fault) => {
                self.drop_instance(live);
                return Err(fault);
            }
        };
        let Some(why) = refused else {
            return Ok(());
        };
        self.drop_instance(live);
        Err(Fault {
            kind: FaultKind::ActivateFailed,
            reason: summarize(format!("`{}` refused activation{why}", self.spec.plugin)),
        })
    }

    fn call(&mut self, export: &str, input: &[u8], live: &Live) -> Result<Option<String>, Fault> {
        let plugin = &self.spec.plugin;
        let instance = self.instance.as_ref().ok_or_else(|| not_loaded(plugin))?;
        instance.cancel.store(false, Ordering::Relaxed);
        let answer = instance.call(plugin, export, input);
        if let Err(fault) = &answer
            && matches!(fault.kind, FaultKind::Deadline | FaultKind::OutOfMemory)
        {
            self.drop_instance(live);
        }
        answer
    }

    /// An export's answer as the type the ABI gives it.
    fn ask<T: serde::de::DeserializeOwned>(
        &mut self,
        export: &str,
        input: &[u8],
        cap: usize,
        live: &Live,
    ) -> Result<Option<T>, Fault> {
        self.ensure(live)?;
        if !self.exports.contains(export) {
            return Ok(None);
        }
        let answer = self.call(export, input, live)?;
        answer
            .map(|text| read_answer(&self.spec.plugin, export, text.as_bytes(), cap))
            .transpose()
    }
}

impl JsBackend {
    pub fn new(outbox: mpsc::Sender<FromHelper>) -> Self {
        JsBackend {
            outbox,
            loaded: Mutex::default(),
            live: Live::default(),
            held: Mutex::default(),
            waits: Mutex::new(None),
            settle: settle::Settle::default(),
        }
    }

    fn has(&self, plugin: &PluginId) -> bool {
        lock(&self.loaded).contains_key(plugin)
    }

    fn with<T>(
        &self,
        plugin: &PluginId,
        run: impl FnOnce(&mut Loaded) -> Result<T, Fault>,
    ) -> Result<T, Fault> {
        let slot = lock(&self.loaded).get(plugin).cloned();
        let slot = slot.ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = lock(&slot);
        run(&mut loaded)
    }
}

impl Backend for JsBackend {
    fn load(&self, spec: LoadSpec) -> Result<(), Fault> {
        if self.with(&spec.plugin, |loaded| Ok(loaded.spec == spec)) == Ok(true) {
            return Ok(());
        }
        let _job = self.settle.job();
        let unread =
            |error| bad_module(format!("`{}` can't be read: {error}", spec.entry.display()));
        let size = std::fs::metadata(&spec.entry).map_err(unread)?.len();
        if size > MAX_MODULE_BYTES {
            return Err(bad_module(format!(
                "`{}` is {size} bytes; a module is at most {MAX_MODULE_BYTES}",
                spec.entry.display()
            )));
        }
        let source: Arc<str> = std::fs::read_to_string(&spec.entry).map_err(unread)?.into();
        // Run once with no host behind it, to know what it exports.
        let probe = Arc::new(AtomicBool::new(false));
        let names = Instance::new(&spec, &source, None, &Arc::default(), probe)
            .and_then(|instance| instance.call(&spec.plugin, "", b""))
            .map_err(|fault| bad_module(fault.reason))?
            .unwrap_or_default();
        let exports = serde_json::from_str(&names).unwrap_or_default();
        let held = Arc::clone(lock(&self.held).entry(spec.plugin.clone()).or_default());
        let waits = lock(&self.waits).clone();
        let channel = host::Channel::new(spec.plugin.clone(), self.outbox.clone(), waits);
        let loaded = Loaded {
            state: spec.state.clone(),
            channel: Arc::new(channel),
            instance: None,
            source,
            exports,
            held,
            spec,
        };
        lock(&self.loaded).insert(loaded.spec.plugin.clone(), Arc::new(Mutex::new(loaded)));
        Ok(())
    }

    fn unload(&self, plugin: &PluginId) {
        let _job = self.settle.job();
        lock(&self.loaded).remove(plugin);
        lock(&self.live).remove(plugin);
        lock(&self.held).remove(plugin);
    }

    fn activate(&self, plugin: &PluginId) -> Result<Option<String>, Fault> {
        let _job = self.settle.job();
        self.with(plugin, |loaded| {
            loaded.ensure(&self.live)?;
            Ok(loaded.state.clone())
        })
    }

    fn has_export(&self, plugin: &PluginId, export: &str) -> bool {
        self.with(plugin, |loaded| Ok(loaded.exports.contains(export))) == Ok(true)
    }

    fn deactivate(&self, plugin: &PluginId) -> Result<Option<String>, Fault> {
        self.with(plugin, |loaded| {
            loaded.channel.forget_timers();
            if loaded.instance.is_none() {
                return Ok(None);
            }
            let answer =
                loaded.ask::<DeactivatePayload>("ib_deactivate", b"", usize::MAX, &self.live);
            let _job = self.settle.job();
            loaded.drop_instance(&self.live);
            loaded.state = answer?
                .and_then(|payload| payload.state)
                .map(|state| cut(state, MAX_HANDOFF_BYTES));
            Ok(loaded.state.clone())
        })
    }

    fn event(&self, plugin: &PluginId, events: &Events) -> Result<(), Fault> {
        self.with(plugin, |loaded| {
            if events.is_empty() {
                loaded.channel.ticked();
            }
            loaded
                .ask::<serde_json::Value>("ib_event", &events.batch(), usize::MAX, &self.live)
                .map(|_| ())
        })
    }

    fn hook(&self, plugin: &PluginId, request: &HookRequest) -> Result<HookOutcome, Fault> {
        let bytes = encode(request)?;
        let cap = MAX_PAYLOAD_BYTES.max(bytes.len());
        self.with(plugin, |loaded| {
            let answer = loaded.ask("ib_hook", &bytes, cap, &self.live)?;
            Ok(answer.unwrap_or(HookOutcome::Unchanged))
        })
    }

    fn command(
        &self,
        plugin: &PluginId,
        command: &CommandInvocation,
    ) -> Result<CommandOutcome, Fault> {
        let bytes = encode(command)?;
        self.with(plugin, |loaded| {
            loaded
                .ask("ib_command", &bytes, usize::MAX, &self.live)?
                .ok_or_else(|| Fault {
                    kind: FaultKind::BadAnswer,
                    reason: format!("`{plugin}`'s ib_command answered nothing"),
                })
        })
    }

    fn invoke(
        &self,
        plugin: &PluginId,
        function: &str,
        args: &[u8],
    ) -> Result<Option<Vec<u8>>, Fault> {
        self.with(plugin, |loaded| {
            loaded.ensure(&self.live)?;
            let answer = loaded.call(function, args, &self.live)?;
            Ok(answer.map(String::into_bytes))
        })
    }

    fn answer(&self, plugin: &PluginId, results: &[CallResult]) -> Result<(), Fault> {
        self.with(plugin, |loaded| {
            let Some(instance) = &loaded.instance else {
                return Ok(());
            };
            let first = instance.first_call;
            let results: Vec<_> = results.iter().filter(|one| one.call >= first).collect();
            if results.is_empty() {
                return Ok(());
            }
            let bytes = encode(&Batch {
                events: &[],
                results,
                topics: &[],
            })?;
            loaded
                .ask::<serde_json::Value>("ib_event", &bytes, usize::MAX, &self.live)
                .map(|_| ())
        })
    }

    fn evict(&self, plugin: &PluginId) {
        let _job = self.settle.job();
        let _ = self.with(plugin, |loaded| {
            loaded.drop_instance(&self.live);
            Ok(())
        });
    }

    fn memory_pages(&self, plugin: &PluginId) -> Option<u32> {
        self.with(plugin, |loaded| {
            Ok(loaded.instance.as_ref().map(|_| loaded.spec.memory_pages))
        })
        .ok()
        .flatten()
    }

    fn memory_bytes(&self, plugin: &PluginId) -> Option<u64> {
        let held = lock(&self.held).get(plugin).cloned()?;
        Some(held.load(Ordering::Relaxed) as u64)
    }

    fn cancel_handle(&self, plugin: &PluginId) -> Option<CancelToken> {
        if !self.has(plugin) {
            return None;
        }
        let live = Arc::clone(&self.live);
        let plugin = plugin.clone();
        Some(Arc::new(move || {
            if let Some(cancel) = lock(&live).get(&plugin) {
                cancel.store(true, Ordering::Relaxed);
            }
        }))
    }

    fn set_wait_sink(&self, waits: Waits) {
        *lock(&self.waits) = Some(waits);
    }
}
