//! One plugin's QuickJS VM: a runtime of its own, with its memory limit, its
//! deadline and its heap, so a call on one never waits for another's.

use std::ffi::CString;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::HostCall;
use icebreak_plugin_api::message::{Fault, FaultKind};
use rquickjs::{CatchResultExt, CaughtError, Context, Ctx, Exception, Function, Persistent};
use rquickjs::{Runtime, TypedArray, context::EvalOptions, qjs};

use super::answer::{bad_module, shown, summarize};
use super::heap::Counted;
use super::{host, stop};
use crate::backend::LoadSpec;

const PRELUDE: &str = include_str!("prelude.js");

/// What a runaway recursion may use of a worker's 2 MiB stack.
const STACK_BYTES: usize = 512 * 1024;

struct CachedDispatch(Persistent<Function<'static>>);

// SAFETY: `Instance` lives behind `Mutex<Loaded>`, so only one thread accesses
// the QuickJS runtime and its persistent handle at a time; `dispatch` is
// declared before `context` so it drops before the runtime.
unsafe impl Send for CachedDispatch {}

pub(super) struct Instance {
    pub(super) first_call: u64,
    dispatch: CachedDispatch,
    context: Context,
    pub(super) cancel: Arc<AtomicBool>,
}

/// Why a call failed, as the ABI names it.
fn fault(plugin: &PluginId, what: &str, error: CaughtError<'_>, cancel: &AtomicBool) -> Fault {
    let kind = if cancel.load(Ordering::Relaxed) {
        FaultKind::Deadline
    } else {
        match &error {
            CaughtError::Exception(thrown)
                if thrown.message().is_some_and(|text| text == "out of memory") =>
            {
                FaultKind::OutOfMemory
            }
            _ => FaultKind::Trap,
        }
    };
    Fault {
        kind,
        reason: summarize(format!("`{plugin}`'s {what}: {error}")),
    }
}

fn thrown(ctx: &Ctx<'_>, error: impl std::fmt::Display) -> rquickjs::Error {
    Exception::throw_message(ctx, &error.to_string())
}

fn to_bytes<'js>(ctx: Ctx<'js>, text: String) -> rquickjs::Result<TypedArray<'js, u8>> {
    TypedArray::new(ctx, text.into_bytes())
}

fn request(ctx: &Ctx<'_>, channel: &host::Channel, text: &str) -> rquickjs::Result<HostCall> {
    channel.admit().map_err(|error| thrown(ctx, error))?;
    if text.len() > host::MAX_HOST_CALL_BYTES {
        return Err(thrown(ctx, "a host call past its size limit"));
    }
    serde_json::from_str(text).map_err(|error| thrown(ctx, error))
}

impl Instance {
    /// A runtime with the script run in it, up to its `register`.
    pub(super) fn new(
        spec: &LoadSpec,
        source: &str,
        channel: Option<&Arc<host::Channel>>,
        held: &Arc<AtomicUsize>,
        cancel: Arc<AtomicBool>,
    ) -> Result<Instance, Fault> {
        let plugin = &spec.plugin;
        let first_call = host::first_unissued_call();
        let made = |error: rquickjs::Error| bad_module(format!("`{plugin}` got no VM: {error}"));
        let heap = Counted::new(Arc::clone(held), spec.memory_pages as usize * 65_536);
        let room = heap.room();
        let runtime = Runtime::new_with_alloc(heap).map_err(made)?;
        runtime.set_max_stack_size(STACK_BYTES);
        let context = Context::full(&runtime).map_err(made)?;
        stop::install(
            &runtime,
            &context,
            Arc::clone(&cancel),
            room,
            channel.is_none(),
        );
        let dispatch = context.with(|ctx| {
            let run = || -> rquickjs::Result<CachedDispatch> {
                let calls = channel.cloned();
                let call = Function::new(ctx.clone(), move |ctx: Ctx<'_>, text: String| {
                    let Some(channel) = &calls else {
                        return Ok("\"unsupported\"".to_owned());
                    };
                    let call = request(&ctx, channel, &text)?;
                    let answer =
                        host::called(channel, call).map_err(|error| thrown(&ctx, error))?;
                    serde_json::to_string(&answer).map_err(|error| thrown(&ctx, error))
                })?;
                let posts = channel.cloned();
                let post = Function::new(ctx.clone(), move |ctx: Ctx<'_>, text: String| {
                    let Some(channel) = &posts else {
                        return Ok(());
                    };
                    let post = request(&ctx, channel, &text)?;
                    host::posted(channel, post).map_err(|error| thrown(&ctx, error))
                })?;
                let to_bytes = Function::new(ctx.clone(), to_bytes)?;
                let to_text = Function::new(
                    ctx.clone(),
                    |bytes: TypedArray<'_, u8>, lossy: bool| -> Option<String> {
                        // SAFETY: copied out before any script runs again.
                        let bytes = unsafe { bytes.as_bytes() }?;
                        if lossy {
                            Some(String::from_utf8_lossy(bytes).into_owned())
                        } else {
                            std::str::from_utf8(bytes).ok().map(str::to_owned)
                        }
                    },
                )?;
                let prelude: Function<'_> = ctx.eval(PRELUDE)?;
                let dispatch: Function<'_> = prelude.call((call, post, to_bytes, to_text))?;
                let mut options = EvalOptions::default();
                options.filename = Some("plugin.js".to_owned());
                ctx.eval_with_options::<(), _>(source, options)?;
                // A promise may have answered the cancel with a rejection.
                if cancel.load(Ordering::Relaxed) {
                    return Err(thrown(&ctx, "out of time"));
                }
                Ok(CachedDispatch(Persistent::save(&ctx, dispatch)))
            };
            run()
                .catch(&ctx)
                .map_err(|error| fault(plugin, "script", error, &cancel))
        })?;
        Ok(Instance {
            first_call,
            dispatch,
            context,
            cancel,
        })
    }

    pub(super) fn call(
        &self,
        plugin: &PluginId,
        export: &str,
        input: &[u8],
    ) -> Result<Option<String>, Fault> {
        self.context.with(|ctx| {
            let run = || -> rquickjs::Result<Option<String>> {
                let text = std::str::from_utf8(input).map_err(|error| thrown(&ctx, error))?;
                let dispatch = self.dispatch.0.clone().restore(&ctx)?;
                let answer = dispatch.call((export, text))?;
                // Work a promise left: the call isn't over until it ran.
                stop::run_jobs(&ctx, &self.cancel);
                if self.cancel.load(Ordering::Relaxed) {
                    return Err(thrown(&ctx, "out of time"));
                }
                Ok(answer)
            };
            run()
                .catch(&ctx)
                .map_err(|error| fault(plugin, shown(export), error, &self.cancel))
        })
    }
}

/// Refuses a source QuickJS can't parse. None of it runs: it is only compiled.
pub(crate) fn check_syntax(source: &str) -> Result<(), String> {
    let runtime = Runtime::new().map_err(|error| error.to_string())?;
    runtime.set_max_stack_size(STACK_BYTES);
    let context = Context::full(&runtime).map_err(|error| error.to_string())?;
    let text = CString::new(source).map_err(|_| "it contains NUL bytes".to_owned())?;
    context.with(|ctx| {
        // SAFETY: `text` is NUL-terminated and outlives the call, its length is
        // the source's own, and the value answered is owned and freed here.
        let refused = unsafe {
            let raw = ctx.as_raw().as_ptr();
            let value = qjs::JS_Eval(
                raw,
                text.as_ptr(),
                source.len() as _,
                c"plugin.js".as_ptr(),
                (qjs::JS_EVAL_TYPE_GLOBAL
                    | qjs::JS_EVAL_FLAG_STRICT
                    | qjs::JS_EVAL_FLAG_COMPILE_ONLY) as i32,
            );
            let refused = qjs::JS_IsException(value);
            qjs::JS_FreeValue(raw, value);
            refused
        };
        if !refused {
            return Ok(());
        }
        Err(CaughtError::from_error(&ctx, rquickjs::Error::Exception)
            .to_string()
            .trim()
            .to_owned())
    })
}
