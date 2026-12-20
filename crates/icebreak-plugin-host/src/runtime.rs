//! The Luau plugin runtime: sandboxed per-plugin VMs, memory limits, deadlines,
//! and host calls.
//!
//! `host` builds this with [`LuauBackend::new`]; the scheduler drives it
//! through [`Backend`] and knows nothing else about it.
//!
//! Each active plugin gets its own sandboxed [`mlua::Lua`] VM (`sandbox(true)`)
//! with a hard byte limit (`set_memory_limit`) derived from `LoadSpec`'s 64 KiB
//! page budget, byte-exact accounting (`used_memory`), preemptive deadline
//! cancellation (`set_interrupt`), and the host-call [`host::Channel`].
//!
//! Dropping an instance tears down its VM immediately, and [`LuauBackend::collect_garbage`]
//! can also reclaim temporary heap spikes in place without evicting state.

pub(crate) mod host;
pub(crate) mod kept;
pub(crate) mod settle;
#[cfg(test)]
mod tests;
mod vm;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};

use mlua::Table;
use mlua::chunk::ChunkMode;
use serde::Serialize;
use serde::de::DeserializeOwned;

use icebreak_plugin_api::call::{CommandInvocation, CommandOutcome};
use icebreak_plugin_api::event::{EventEnvelope, TopicEvent};
use icebreak_plugin_api::guest::{ActivatePayload, CallResult, DeactivatePayload};
use icebreak_plugin_api::hook::{HookOutcome, HookRequest};
use icebreak_plugin_api::limits::{MAX_HANDOFF_BYTES, MAX_MODULE_BYTES, MAX_PAYLOAD_BYTES};
use icebreak_plugin_api::message::{Fault, FaultKind, FromHelper};
use icebreak_plugin_api::{API_VERSION, PluginId};

use crate::backend::{Backend, CancelToken, Events, LoadSpec, Waits};

use self::vm::{
    Fired, Instance, bad_module, build_vm, classify, compile_source, cut, encode, invoke_export,
    not_loaded, probe_exports, read_answer, summarize,
};

/// The Luau implementation of [`Backend`].
pub struct LuauBackend {
    outbox: mpsc::Sender<FromHelper>,
    loaded: Mutex<HashMap<PluginId, Arc<Mutex<Loaded>>>>,
    live: LiveMap,
    waits: Mutex<Option<Waits>>,
    memories: Mutex<HashMap<PluginId, Arc<AtomicU64>>>,
    settle: settle::Settle,
}

type LiveMap = Arc<Mutex<HashMap<PluginId, Arc<Fired>>>>;

impl LuauBackend {
    /// Starts a Luau backend that sends host calls and logs to `outbox`.
    pub fn new(outbox: mpsc::Sender<FromHelper>) -> Self {
        LuauBackend {
            outbox,
            loaded: Mutex::new(HashMap::new()),
            live: LiveMap::default(),
            waits: Mutex::new(None),
            memories: Mutex::new(HashMap::new()),
            settle: settle::Settle::default(),
        }
    }

    /// Runs a full GC cycle on an active plugin and trims allocator pages,
    /// returning the updated live VM byte count if the plugin is active.
    pub fn collect_garbage(&self, plugin: &PluginId) -> Option<u64> {
        let slot = self.slot(plugin)?;
        let loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let instance = loaded.instance.as_ref()?;
        let _ = instance.lua.gc_collect();
        let bytes = instance.lua.used_memory() as u64;
        loaded.memory.store(bytes, Ordering::Relaxed);
        settle::give_back();
        Some(bytes)
    }

    fn slot(&self, plugin: &PluginId) -> Option<Arc<Mutex<Loaded>>> {
        self.loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(plugin)
            .cloned()
    }

    fn forget(&self, plugin: &PluginId) {
        if let Ok(mut live) = self.live.lock() {
            live.remove(plugin);
        }
    }
}

impl Backend for LuauBackend {
    fn load(&self, spec: LoadSpec) -> Result<(), Fault> {
        if let Some(slot) = self.slot(&spec.plugin)
            && slot.lock().unwrap_or_else(PoisonError::into_inner).spec == spec
        {
            return Ok(());
        }
        let _job = self.settle.job();
        let metadata = std::fs::metadata(&spec.entry).map_err(|error| {
            bad_module(format!("`{}` can't be read: {error}", spec.entry.display()))
        })?;
        if metadata.len() > MAX_MODULE_BYTES {
            return Err(bad_module(format!(
                "`{}` is {} bytes; a module is at most {MAX_MODULE_BYTES}",
                spec.entry.display(),
                metadata.len()
            )));
        }
        let source = std::fs::read_to_string(&spec.entry).map_err(|error| {
            bad_module(format!("`{}` can't be read: {error}", spec.entry.display()))
        })?;
        let bytecode = compile_source(&spec.plugin, &source)?;
        let exports = probe_exports(&spec, &bytecode)?;

        let waits = self
            .waits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let channel = Arc::new(host::Channel::new(
            spec.plugin.clone(),
            self.outbox.clone(),
            waits,
        ));
        let state = spec.state.clone();
        let memory = Arc::clone(
            self.memories
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(spec.plugin.clone())
                .or_default(),
        );
        memory.store(0, Ordering::Relaxed);
        let mut loaded = self.loaded.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.insert(
            spec.plugin.clone(),
            Arc::new(Mutex::new(Loaded {
                spec,
                bytecode,
                exports,
                channel,
                instance: None,
                state,
                memory,
            })),
        );
        Ok(())
    }

    fn unload(&self, plugin: &PluginId) {
        let _job = self.settle.job();
        self.loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(plugin);
        self.memories
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(plugin);
        self.forget(plugin);
    }

    fn activate(&self, plugin: &PluginId) -> Result<Option<String>, Fault> {
        let _job = self.settle.job();
        let slot = self.slot(plugin).ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.ensure(&self.live)?;
        Ok(loaded.state.clone())
    }

    fn has_export(&self, plugin: &PluginId, export: &str) -> bool {
        let Some(slot) = self.slot(plugin) else {
            return false;
        };
        slot.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .exports
            .contains(export)
    }

    fn deactivate(&self, plugin: &PluginId) -> Result<Option<String>, Fault> {
        let Some(slot) = self.slot(plugin) else {
            return Ok(None);
        };
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.channel.forget_timers();
        if loaded.instance.is_none() {
            return Ok(None);
        }
        let answer = if loaded.exports.contains("yf_deactivate") {
            loaded.call::<DeactivatePayload>("yf_deactivate", &[], &self.live)
        } else {
            Ok(None)
        };
        let _job = self.settle.job();
        loaded.drop_instance(&self.live);
        let payload = answer?;
        let state = payload
            .and_then(|payload| payload.state)
            .map(|state| cut(state, MAX_HANDOFF_BYTES));
        loaded.state.clone_from(&state);
        Ok(state)
    }

    fn event(&self, plugin: &PluginId, events: &Events) -> Result<(), Fault> {
        let bytes = events.batch();
        let slot = self.slot(plugin).ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if events.is_empty() {
            loaded.channel.ticked();
        }
        loaded.ensure(&self.live)?;
        if !loaded.exports.contains("yf_event") {
            return Ok(());
        }
        loaded
            .call::<serde_json::Value>("yf_event", &bytes, &self.live)
            .map(|_| ())
    }

    fn hook(&self, plugin: &PluginId, request: &HookRequest) -> Result<HookOutcome, Fault> {
        let bytes = encode(request)?;
        let cap = MAX_PAYLOAD_BYTES.max(bytes.len());
        let slot = self.slot(plugin).ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.ensure(&self.live)?;
        if !loaded.exports.contains("yf_hook") {
            return Ok(HookOutcome::Unchanged);
        }
        Ok(loaded
            .call_within::<HookOutcome>("yf_hook", &bytes, cap, &self.live)?
            .unwrap_or(HookOutcome::Unchanged))
    }

    fn command(
        &self,
        plugin: &PluginId,
        command: &CommandInvocation,
    ) -> Result<CommandOutcome, Fault> {
        let bytes = encode(command)?;
        let slot = self.slot(plugin).ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.ensure(&self.live)?;
        if !loaded.exports.contains("yf_command") {
            return Err(Fault {
                kind: FaultKind::BadAnswer,
                reason: format!("`{plugin}`'s yf_command answered nothing"),
            });
        }
        loaded
            .call::<CommandOutcome>("yf_command", &bytes, &self.live)?
            .ok_or_else(|| Fault {
                kind: FaultKind::BadAnswer,
                reason: format!("`{plugin}`'s yf_command answered nothing"),
            })
    }

    fn invoke(
        &self,
        plugin: &PluginId,
        function: &str,
        args: &[u8],
    ) -> Result<Option<Vec<u8>>, Fault> {
        let slot = self.slot(plugin).ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.ensure(&self.live)?;
        loaded.call_bytes(function, args, &self.live)
    }

    fn answer(&self, plugin: &PluginId, results: &[CallResult]) -> Result<(), Fault> {
        let slot = self.slot(plugin).ok_or_else(|| not_loaded(plugin))?;
        let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(instance) = &loaded.instance else {
            return Ok(());
        };
        let first_call = instance.first_call;
        let current = |result: &CallResult| result.call >= first_call;
        let bytes = if results.iter().all(current) {
            encode(&Batch {
                events: &[],
                results,
                topics: &[],
            })?
        } else {
            let surviving: Vec<_> = results.iter().filter(|result| current(result)).collect();
            if surviving.is_empty() {
                return Ok(());
            }
            encode(&Batch {
                events: &[],
                results: surviving,
                topics: &[],
            })?
        };
        if !loaded.exports.contains("yf_event") {
            return Ok(());
        }
        loaded
            .call::<serde_json::Value>("yf_event", &bytes, &self.live)
            .map(|_| ())
    }

    fn evict(&self, plugin: &PluginId) {
        let _job = self.settle.job();
        if let Some(slot) = self.slot(plugin) {
            let mut loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
            loaded.drop_instance(&self.live);
        }
        self.forget(plugin);
    }

    fn memory_pages(&self, plugin: &PluginId) -> Option<u32> {
        let slot = self.slot(plugin)?;
        let loaded = slot.lock().unwrap_or_else(PoisonError::into_inner);
        loaded.instance.as_ref().map(|_| loaded.spec.memory_pages)
    }

    fn memory_bytes(&self, plugin: &PluginId) -> Option<u64> {
        self.memories
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(plugin)
            .map(|counter| counter.load(Ordering::Relaxed))
    }

    fn cancel_handle(&self, plugin: &PluginId) -> Option<CancelToken> {
        self.slot(plugin)?;
        let live = Arc::clone(&self.live);
        let id = plugin.clone();
        Some(Arc::new(move || {
            let fired = live.lock().ok().and_then(|live| live.get(&id).cloned());
            if let Some(fired) = fired {
                fired.set();
            }
        }))
    }

    fn set_wait_sink(&self, waits: Waits) {
        *self.waits.lock().unwrap_or_else(PoisonError::into_inner) = Some(waits);
    }
}

struct Loaded {
    spec: LoadSpec,
    bytecode: Vec<u8>,
    exports: HashSet<String>,
    channel: Arc<host::Channel>,
    instance: Option<Instance>,
    state: Option<String>,
    memory: Arc<AtomicU64>,
}

impl Loaded {
    fn drop_instance(&mut self, live: &LiveMap) {
        if let Some(instance) = self.instance.take() {
            let _ = instance.lua.gc_collect();
            drop(instance);
        }
        self.memory.store(0, Ordering::Relaxed);
        if let Ok(mut live) = live.lock() {
            live.remove(&self.spec.plugin);
        }
    }

    fn ensure(&mut self, live: &LiveMap) -> Result<(), Fault> {
        if self.instance.is_some() {
            return Ok(());
        }
        let first_call = host::first_unissued_call();
        let cancel = Arc::new(Fired::default());
        let lua = build_vm(&self.spec, &self.channel, &self.memory, &cancel)?;
        if let Ok(mut live) = live.lock() {
            live.insert(self.spec.plugin.clone(), Arc::clone(&cancel));
        }

        cancel.begin();
        let module = lua
            .load(&self.bytecode)
            .set_mode(ChunkMode::Binary)
            .set_name(self.spec.plugin.as_str())
            .eval::<Table>();
        let cancelled = cancel.take();
        let table = match module {
            Ok(table) => table,
            Err(error) => {
                if let Ok(mut live) = live.lock() {
                    live.remove(&self.spec.plugin);
                }
                let (kind, _) = classify(&error, cancelled);
                return Err(Fault {
                    kind,
                    reason: summarize(format!(
                        "`{}` failed to initialize: {error}",
                        self.spec.plugin
                    )),
                });
            }
        };

        let exports = lua.create_registry_value(table).map_err(|error| {
            let (kind, _) = classify(&error, false);
            Fault {
                kind,
                reason: summarize(format!(
                    "`{}` failed to keep export table: {error}",
                    self.spec.plugin
                )),
            }
        })?;
        self.memory
            .store(lua.used_memory() as u64, Ordering::Relaxed);
        self.instance = Some(Instance {
            first_call,
            lua,
            exports,
            cancel,
        });

        if !self.exports.contains("yf_activate") {
            return Ok(());
        }
        let payload = ActivatePayload {
            api: API_VERSION,
            plugin: self.spec.plugin.clone(),
            state: self.state.clone(),
        };
        let bytes = encode(&payload)?;
        match self.call::<serde_json::Value>("yf_activate", &bytes, live) {
            Ok(Some(serde_json::Value::Bool(false))) => {
                self.drop_instance(live);
                Err(Fault {
                    kind: FaultKind::ActivateFailed,
                    reason: format!("`{}` refused activation", self.spec.plugin),
                })
            }
            Ok(Some(value))
                if value
                    .get("error")
                    .and_then(serde_json::Value::as_str)
                    .is_some() =>
            {
                let message = value["error"].as_str().unwrap_or("activation refused");
                self.drop_instance(live);
                Err(Fault {
                    kind: FaultKind::ActivateFailed,
                    reason: summarize(format!(
                        "`{}` refused activation: {message}",
                        self.spec.plugin
                    )),
                })
            }
            Ok(_) => Ok(()),
            Err(fault) => {
                self.drop_instance(live);
                let kind = match fault.kind {
                    FaultKind::BadAnswer => FaultKind::ActivateFailed,
                    kind => kind,
                };
                Err(Fault {
                    kind,
                    reason: format!("yf_activate: {}", fault.reason),
                })
            }
        }
    }

    fn call<T: DeserializeOwned>(
        &mut self,
        export: &str,
        input: &[u8],
        live: &LiveMap,
    ) -> Result<Option<T>, Fault> {
        self.call_within(export, input, usize::MAX, live)
    }

    fn call_within<T: DeserializeOwned>(
        &mut self,
        export: &str,
        input: &[u8],
        cap: usize,
        live: &LiveMap,
    ) -> Result<Option<T>, Fault> {
        let plugin = self.spec.plugin.clone();
        self.call_raw(export, input, live, |bytes| {
            read_answer(&plugin, export, bytes, cap)
        })
    }

    fn call_bytes(
        &mut self,
        export: &str,
        input: &[u8],
        live: &LiveMap,
    ) -> Result<Option<Vec<u8>>, Fault> {
        self.call_raw(export, input, live, |bytes| Ok(bytes.to_vec()))
    }

    fn call_raw<T>(
        &mut self,
        export: &str,
        input: &[u8],
        live: &LiveMap,
        read: impl FnOnce(&[u8]) -> Result<T, Fault>,
    ) -> Result<Option<T>, Fault> {
        let plugin = self.spec.plugin.clone();
        let Some(instance) = self.instance.as_ref() else {
            return Err(not_loaded(&plugin));
        };
        let cancel = Arc::clone(&instance.cancel);
        cancel.begin();
        let outcome = invoke_export(instance, export, input);
        let cancelled = cancel.take();
        let used = instance.lua.used_memory() as u64;
        self.memory.store(used, Ordering::Relaxed);

        match outcome {
            Ok(None) => Ok(None),
            Ok(Some(bytes)) => read(&bytes).map(Some),
            Err(error) => {
                let (kind, discard) = classify(&error, cancelled);
                let fault = Fault {
                    kind,
                    reason: summarize(format!("`{plugin}`'s {export}: {error}")),
                };
                if discard {
                    self.drop_instance(live);
                }
                Err(fault)
            }
        }
    }
}

#[derive(Serialize)]
struct Batch<'a, R> {
    events: &'a [EventEnvelope],
    results: R,
    #[serde(skip_serializing_if = "<[TopicEvent]>::is_empty")]
    topics: &'a [TopicEvent],
}
