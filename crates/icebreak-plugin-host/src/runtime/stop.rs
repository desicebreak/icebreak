//! Making a cancel stick.
//!
//! QuickJS throws an error no `catch` takes when its interrupt handler says
//! stop, and two things get round it: a promise's own machinery answers it with
//! a rejection and carries on, and a full heap has no room for the error, so
//! `null` is thrown, which any `catch` takes.
//!
//! So from the first time it says stop, the handler also takes the stack away
//! and gives the heap room for the error. Only the frames already running are
//! left, since nothing more can be entered: each can swallow one interrupt at
//! most, and the next lands where nothing does. Work a promise left runs a job
//! at a time, and none starts after the cancel.
//!
//! The room for the error also keeps the helper alive. Where settling an async
//! function fails with an error a `catch` takes, QuickJS calls `abort`, and an
//! interrupt in a full heap is how that happens (`tests/heap_full.rs`).

use std::ptr::{self, NonNull};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rquickjs::{Context, Ctx, Runtime, qjs};

use super::heap::Room;
use crate::scheduler::ThreadClock;

/// How much processor time a script's top level may take while loading, where
/// no watchdog times it.
const LOAD_TIME: Duration = Duration::from_millis(250);

/// The runtime a handler was set on.
struct Raw(NonNull<qjs::JSRuntime>);

// SAFETY: only the interrupt handler uses it, which the runtime that owns it
// calls, on the thread that is inside it.
unsafe impl Send for Raw {}

impl Raw {
    /// Leaves no stack for another call. Zero would mean no limit.
    fn take_stack(&self) {
        // SAFETY: the runtime is alive, as it is running its own handler, and
        // this only writes its two stack limits.
        unsafe { qjs::JS_SetMaxStackSize(self.0.as_ptr(), 1) };
    }
}

/// What a load has used: its thread's processor time, or the wall clock where
/// that can't be read.
struct Loading {
    clock: Option<ThreadClock>,
    since: Instant,
}

impl Loading {
    fn over(&self) -> bool {
        let used = match &self.clock {
            Some(clock) => clock.used(),
            None => self.since.elapsed(),
        };
        used >= LOAD_TIME
    }
}

fn raw(ctx: &Ctx<'_>) -> *mut qjs::JSRuntime {
    // SAFETY: a live context's runtime.
    unsafe { qjs::JS_GetRuntime(ctx.as_raw().as_ptr()) }
}

/// Sets the runtime to stop what it runs once `cancel` is set, or, for a
/// `load`, once its top level has had its time.
pub(super) fn install(
    runtime: &Runtime,
    context: &Context,
    cancel: Arc<AtomicBool>,
    room: Room,
    load: bool,
) {
    let inside = context.with(|ctx| NonNull::new(raw(&ctx)).map(Raw));
    let loading = load.then(|| Loading {
        clock: ThreadClock::current(),
        since: Instant::now(),
    });
    runtime.set_interrupt_handler(Some(Box::new(move || {
        if loading.as_ref().is_some_and(Loading::over) {
            cancel.store(true, Ordering::Relaxed);
        }
        let stop = cancel.load(Ordering::Relaxed);
        if stop {
            room.for_the_error();
            if let Some(inside) = &inside {
                inside.take_stack();
            }
        }
        stop
    })));
}

/// Runs the work promises left, until there is none, one of them throws, or the
/// call is cancelled: an interrupt a promise swallowed queues more.
pub(super) fn run_jobs(ctx: &Ctx<'_>, cancel: &AtomicBool) {
    let runtime = raw(ctx);
    while !cancel.load(Ordering::Relaxed) {
        let mut of = ptr::null_mut();
        // SAFETY: the runtime of a context this thread is inside, whose one
        // context every job belongs to.
        let ran = unsafe { qjs::JS_ExecutePendingJob(runtime, &raw mut of) };
        if ran <= 0 {
            if ran < 0 {
                drop(ctx.catch());
            }
            return;
        }
    }
}
