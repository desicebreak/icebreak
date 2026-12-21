use super::*;

/// The state the workers, the watchdog and the run loop share.
pub(super) struct Shared<B> {
    pub(super) state: Mutex<State>,
    /// Signalled when a task becomes ready or the loop is stopping.
    pub(super) work: Condvar,
    /// Signalled when a deadline is added, removed, or has passed.
    pub(super) watch: Condvar,
    /// The runtime, shared without a lock of its own: every call takes the lock
    /// of the plugin it runs on, so a background event and an interactive send
    /// don't wait for each other.
    pub(super) backend: B,
    pub(super) outbox: Outbox,
    pub(super) waker: Waker,
}

/// One worker: claim a task, run it, let go of its plugins.
pub(super) fn work<B: Backend + 'static>(shared: Arc<Shared<B>>, take_background: bool) {
    while let Some(task) = shared.next(take_background) {
        shared.run(&task);
        shared.finished(&task);
    }
}

/// The watchdog: the only thread that measures time rather than waiting.
///
/// It sleeps until the earliest deadline it holds, which may be a running
/// call's or an idle instance's, and does nothing in between. A helper with no
/// plugin running and no instance to evict is asleep with no timer at all.
pub(super) fn watch<B: Backend + 'static>(shared: Arc<Shared<B>>) {
    let mut state = lock(&shared.state);
    loop {
        if state.stopping {
            return;
        }
        let now = Instant::now();
        let idle_after = state.idle_after;
        let mut overdue: Vec<u64> = Vec::new();
        let mut idle: Vec<usize> = Vec::new();
        let mut untold: Vec<(PluginId, Duration, u64)> = Vec::new();
        let mut next: Option<Instant> = None;
        let mut latest_overdue: Option<Instant> = None;
        for running in &state.running {
            let Some(deadline) = running.deadline else {
                continue;
            };
            // The guest's own time: what a host call held it for moves the
            // deadline later, and one holding it now keeps it ahead.
            let deadline = running.clock.due(deadline, now);
            // A deadline that fired isn't over: the runtime drops a cancel aimed
            // at a call it isn't holding, so the entry stays overdue until the
            // worker's call comes back and takes it away.
            if deadline <= now {
                overdue.push(running.serial);
                latest_overdue =
                    Some(latest_overdue.map_or(deadline, |at: Instant| at.max(deadline)));
            } else {
                next = earliest(next, deadline);
            }
        }
        for slot in &mut state.slots {
            if !slot.usage_untold {
                continue;
            }
            let at = slot.cpu_told.map_or(now, |told| told + USAGE_EVERY);
            if at <= now {
                slot.usage_untold = false;
                slot.cpu_told = Some(now);
                untold.push((PluginId::clone(&slot.id), slot.cpu, slot.calls));
            } else {
                next = earliest(next, at);
            }
        }
        for (index, slot) in state.slots.iter_mut().enumerate() {
            // A plugin in a hook chain keeps its instance: the next hook has
            // tens of milliseconds, which a fresh instance would spend before
            // the guest ran. Memory is still the budget's to take back.
            let hooked = slot.loaded.as_ref().is_some_and(|loaded| loaded.hooks);
            if !slot.live || slot.busy || slot.has_work() || !slot.unheld() || hooked {
                continue;
            }
            let at = slot.last_call + idle_after;
            if at <= now {
                // Commit the idle eviction while its eligibility is known. The
                // busy reservation keeps new work off the slot until the
                // backend drop has returned; it then takes the fresh-activation
                // path instead of calling into an instance being dropped.
                slot.live = false;
                slot.busy = true;
                idle.push(index);
            } else {
                next = earliest(next, at);
            }
        }
        if let Some(latest) = latest_overdue {
            // The call is still out, so the watchdog comes back for it: one
            // fire may have been swallowed, and the next one lands. The most
            // recently missed deadline sets the pace, so a fresh miss is
            // re-fired within a millisecond however late an older one is.
            let pace = ((now - latest) / 4).clamp(RE_FIRE, RE_FIRE_MAX);
            next = earliest(next, now + pace);
        }
        if !overdue.is_empty() || !idle.is_empty() || !untold.is_empty() {
            drop(state);
            shared.tell_usage(std::mem::take(&mut untold));
            for serial in &overdue {
                shared.fire(*serial);
            }
            for index in idle {
                shared.evict_reserved(index);
            }
            state = lock(&shared.state);
        }
        state = match next {
            Some(at) => {
                shared
                    .watch
                    .wait_timeout(state, at.saturating_duration_since(now))
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .0
            }
            None => shared
                .watch
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        };
    }
}
