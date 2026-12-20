//! Luau VM construction, sandbox globals, bytecode probing, and fault mapping.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use mlua::chunk::{ChunkMode, Compiler};
use mlua::{Function, Lua, LuaSerdeExt, LuaString, RegistryKey, Table, Value, Variadic, VmState};
use serde::Serialize;
use serde::de::DeserializeOwned;

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::HostCall;
use icebreak_plugin_api::message::{Fault, FaultKind};

use crate::backend::LoadSpec;
use crate::runtime::host;

/// How much of an error message is kept for a fault.
const MAX_REASON_BYTES: usize = 1024;

/// Sentinel message raised from the Luau interrupt hook on a fired deadline.
const CANCELLED: &str = "deadline expired";

/// Maximum interrupt ticks permitted while probing a module's top-level chunk
/// during load, preventing a runaway top-level loop from hanging module load.
const PROBE_INTERRUPT_LIMIT: u32 = 10_000;

/// Per-instance deadline trigger shared with the backend's live map.
#[derive(Default)]
pub(super) struct Fired(AtomicBool);

impl Fired {
    pub(super) fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(super) fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    pub(super) fn begin(&self) {
        self.0.store(false, Ordering::Relaxed);
    }

    pub(super) fn take(&self) -> bool {
        self.0.swap(false, Ordering::Relaxed)
    }
}

/// One live Luau VM instance for an active plugin.
pub(super) struct Instance {
    pub(super) first_call: u64,
    pub(super) lua: Lua,
    pub(super) exports: RegistryKey,
    pub(super) cancel: Arc<Fired>,
}

/// Compiles Luau source once at load time so re-activation skips parsing.
pub(super) fn compile_source(plugin: &PluginId, source: &str) -> Result<Vec<u8>, Fault> {
    Compiler::new()
        .set_optimization_level(2)
        .compile(source)
        .map_err(|error| bad_module(format!("`{plugin}` didn't compile: {error}")))
}

/// Evaluates compiled bytecode once in a temporary sandboxed VM to verify that
/// it returns an exports table and to record which function names it defines.
pub(super) fn probe_exports(spec: &LoadSpec, bytecode: &[u8]) -> Result<HashSet<String>, Fault> {
    let lua = Lua::new();
    // Silence `print` before sandboxing so top-level `print(...)` during module
    // probing can never write to the helper's stdout pipe.
    lua.globals()
        .set(
            "print",
            lua.create_function(|_, _args: Variadic<Value>| Ok(()))
                .map_err(|error| {
                    bad_module(format!(
                        "`{}` failed to configure probe print: {error}",
                        spec.plugin
                    ))
                })?,
        )
        .map_err(|error| {
            bad_module(format!(
                "`{}` failed to install probe print: {error}",
                spec.plugin
            ))
        })?;
    lua.sandbox(true).map_err(|error| {
        bad_module(format!(
            "`{}` failed to sandbox probe VM: {error}",
            spec.plugin
        ))
    })?;
    lua.set_memory_limit(memory_limit_bytes(spec.memory_pages))
        .map_err(|error| {
            bad_module(format!(
                "`{}` failed to set probe memory limit: {error}",
                spec.plugin
            ))
        })?;
    let ticks = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&ticks);
    lua.set_interrupt(move |_lua| {
        if counter.fetch_add(1, Ordering::Relaxed) >= u64::from(PROBE_INTERRUPT_LIMIT) {
            Err(mlua::Error::RuntimeError(
                "module top-level exceeded load instruction limit".to_owned(),
            ))
        } else {
            Ok(VmState::Continue)
        }
    });
    let value: Value = lua
        .load(bytecode)
        .set_mode(ChunkMode::Binary)
        .set_name(spec.plugin.as_str())
        .eval()
        .map_err(|error| {
            bad_module(format!(
                "`{}` failed to load module table: {error}",
                spec.plugin
            ))
        })?;
    let Value::Table(table) = value else {
        return Err(bad_module(format!(
            "`{}` must return a table of handler functions",
            spec.plugin
        )));
    };
    let mut exports = HashSet::new();
    for pair in table.pairs::<Value, Value>() {
        let (key, val) = pair.map_err(|error| {
            bad_module(format!(
                "`{}` export table could not be inspected: {error}",
                spec.plugin
            ))
        })?;
        if let (Value::String(name), Value::Function(_)) = (key, val)
            && let Ok(text) = name.to_str()
        {
            exports.insert(text.to_owned());
        }
    }
    Ok(exports)
}

/// Builds a fresh sandboxed VM with host globals, memory cap, and deadline
/// interrupt installed.
pub(super) fn build_vm(
    spec: &LoadSpec,
    channel: &Arc<host::Channel>,
    memory: &Arc<AtomicU64>,
    cancel: &Arc<Fired>,
) -> Result<Lua, Fault> {
    let lua = Lua::new();
    register_globals(&lua, channel, memory).map_err(|error| {
        bad_module(format!(
            "`{}` failed to set up host globals: {error}",
            spec.plugin
        ))
    })?;
    lua.sandbox(true)
        .map_err(|error| bad_module(format!("`{}` failed to sandbox VM: {error}", spec.plugin)))?;
    lua.set_memory_limit(memory_limit_bytes(spec.memory_pages))
        .map_err(|error| {
            bad_module(format!(
                "`{}` failed to set memory limit: {error}",
                spec.plugin
            ))
        })?;
    let interrupt_flag = Arc::clone(cancel);
    lua.set_interrupt(move |_lua| {
        if interrupt_flag.is_set() {
            Err(mlua::Error::RuntimeError(CANCELLED.to_owned()))
        } else {
            Ok(VmState::Continue)
        }
    });
    Ok(lua)
}

/// Calls one function from the plugin's exported table, passing `input` as a
/// Luau byte string and accepting `nil`, a byte string, or a Lua table as JSON.
pub(super) fn invoke_export(
    instance: &Instance,
    export: &str,
    input: &[u8],
) -> mlua::Result<Option<Vec<u8>>> {
    let table: Table = instance.lua.registry_value(&instance.exports)?;
    let func: Function = table.get(export)?;
    let arg = instance.lua.create_string(input)?;
    let returned: Value = func.call(arg)?;
    match returned {
        Value::Nil => Ok(None),
        Value::String(text) => Ok(Some(text.as_bytes().to_vec())),
        other => {
            let encoded = serde_json::to_vec(&other).map_err(mlua::Error::external)?;
            Ok(Some(encoded))
        }
    }
}

/// Registers `yf_call`, `yf_post`, `yf_json_decode`, `yf_json_encode`, and a
/// pipe-safe `print` on the global table before [`Lua::sandbox`] freezes `_G`.
fn register_globals(
    lua: &Lua,
    channel: &Arc<host::Channel>,
    memory: &Arc<AtomicU64>,
) -> mlua::Result<()> {
    let globals = lua.globals();

    let call_channel = Arc::clone(channel);
    let call_memory = Arc::clone(memory);
    globals.set(
        "yf_call",
        lua.create_function(move |lua, payload: LuaString| {
            call_memory.store(lua.used_memory() as u64, Ordering::Relaxed);
            call_channel.admit().map_err(mlua::Error::external)?;
            let call = parse_host_call(&payload.as_bytes(), "yf_call")?;
            let answer = host::called(&call_channel, call).map_err(mlua::Error::external)?;
            serde_json::to_string(&answer).map_err(mlua::Error::external)
        })?,
    )?;

    let post_channel = Arc::clone(channel);
    let post_memory = Arc::clone(memory);
    globals.set(
        "yf_post",
        lua.create_function(move |lua, payload: LuaString| {
            post_memory.store(lua.used_memory() as u64, Ordering::Relaxed);
            post_channel.admit().map_err(mlua::Error::external)?;
            let post = parse_host_call(&payload.as_bytes(), "yf_post")?;
            host::posted(&post_channel, post).map_err(mlua::Error::external)
        })?,
    )?;

    globals.set(
        "yf_json_decode",
        lua.create_function(|lua, text: LuaString| {
            let value: serde_json::Value =
                serde_json::from_slice(&text.as_bytes()).map_err(mlua::Error::external)?;
            lua.to_value(&value)
        })?,
    )?;

    globals.set(
        "yf_json_encode",
        lua.create_function(|_lua, value: Value| {
            serde_json::to_string(&value).map_err(mlua::Error::external)
        })?,
    )?;

    // Route Luau's global `print` into the plugin's log stream instead of the
    // process's stdout, which carries framed JSON to the parent.
    let print_channel = Arc::clone(channel);
    globals.set(
        "print",
        lua.create_function(move |_lua, args: Variadic<Value>| {
            let mut parts = Vec::with_capacity(args.len());
            for value in args {
                parts.push(value.to_string()?);
            }
            host::log_print(&print_channel, parts.join("\t")).map_err(mlua::Error::external)
        })?,
    )?;

    Ok(())
}

fn parse_host_call(bytes: &[u8], name: &str) -> mlua::Result<HostCall> {
    if bytes.len() > host::MAX_HOST_CALL_BYTES {
        return Err(mlua::Error::RuntimeError(format!(
            "{name} was given {} bytes, and a host call is at most {}",
            bytes.len(),
            host::MAX_HOST_CALL_BYTES
        )));
    }
    serde_json::from_slice(bytes).map_err(|error| {
        mlua::Error::RuntimeError(format!(
            "{name} was given something that is not a host call: {error}"
        ))
    })
}

fn memory_limit_bytes(memory_pages: u32) -> usize {
    (memory_pages as usize).saturating_mul(65_536)
}

pub(super) fn classify(error: &mlua::Error, cancelled: bool) -> (FaultKind, bool) {
    let kind = if cancelled || is_cancelled_error(error) {
        FaultKind::Deadline
    } else if is_memory_error(error) {
        FaultKind::OutOfMemory
    } else {
        FaultKind::Trap
    };
    let discard = matches!(kind, FaultKind::Deadline | FaultKind::OutOfMemory);
    (kind, discard)
}

fn is_memory_error(error: &mlua::Error) -> bool {
    match error {
        mlua::Error::MemoryError(_) => true,
        mlua::Error::CallbackError { cause, .. } => is_memory_error(cause),
        _ => false,
    }
}

fn is_cancelled_error(error: &mlua::Error) -> bool {
    match error {
        mlua::Error::RuntimeError(message) => message == CANCELLED,
        mlua::Error::CallbackError { cause, .. } => is_cancelled_error(cause),
        _ => false,
    }
}

pub(super) fn read_answer<T: DeserializeOwned>(
    plugin: &PluginId,
    export: &str,
    bytes: &[u8],
    cap: usize,
) -> Result<T, Fault> {
    if bytes.len() > cap {
        return Err(Fault {
            kind: FaultKind::BadAnswer,
            reason: format!(
                "`{plugin}`'s {export} answered {} bytes, over its {cap}",
                bytes.len()
            ),
        });
    }
    serde_json::from_slice(bytes).map_err(|error| Fault {
        kind: FaultKind::BadAnswer,
        reason: format!("`{plugin}`'s {export} answered something else than the ABI says: {error}"),
    })
}

pub(super) fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, Fault> {
    serde_json::to_vec(value).map_err(|error| Fault {
        kind: FaultKind::BadAnswer,
        reason: format!("a payload couldn't be written as JSON: {error}"),
    })
}

pub(super) fn bad_module(reason: String) -> Fault {
    Fault {
        kind: FaultKind::BadModule,
        reason,
    }
}

pub(super) fn not_loaded(plugin: &PluginId) -> Fault {
    bad_module(format!("`{plugin}` was never loaded"))
}

pub(super) fn cut(mut text: String, max: usize) -> String {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    text
}

pub(super) fn summarize(reason: String) -> String {
    let truncated = reason.len() > MAX_REASON_BYTES;
    let mut reason = cut(reason, MAX_REASON_BYTES);
    if truncated {
        reason.push('…');
    }
    reason
}
