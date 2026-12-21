use super::*;

impl<B: Backend + 'static> Shared<B> {
    /// The next task this worker may run, waiting until one is ready.
    pub(super) fn next(&self, take_background: bool) -> Option<Arc<Task>> {
        let mut state = lock(&self.state);
        loop {
            if state.stopping {
                return None;
            }
            if let Some(task) = state.claim(take_background) {
                return Some(task);
            }
            state = self
                .work
                .wait(state)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
    }

    /// Lets go of a task's plugins and lets the next worker in.
    ///
    /// This is also where the helper notices that it is finished. The task that
    /// unloaded or evicted the last instance is itself holding that plugin as
    /// busy while it runs, so a check made from inside the task always finds
    /// work in hand; only once it lets go is there nothing left, and the helper
    /// is disposable, so it goes.
    pub(super) fn finished(&self, task: &Task) {
        let mut state = lock(&self.state);
        let now = Instant::now();
        for &slot in task.slots.as_slice() {
            let entry = &mut state.slots[slot];
            entry.busy = false;
            entry.last_call = now;
        }
        self.work.notify_all();
        // The watchdog skips a busy slot when it reckons its next wake-up, so
        // one that looked while this task was still marked busy may be asleep
        // with no deadline at all; the slot's idle clock starts now, and the
        // watchdog has to hear of it or the instance is never evicted.
        self.watch.notify_all();
        drop(state);
        self.check_empty();
    }

    /// Puts a message in the lane and mailbox it belongs to.
    pub(super) fn enqueue(&self, message: Message) {
        let mut state = lock(&self.state);
        match message {
            Message::Load { spec } => {
                let slot = state.slot_for(&spec.plugin);
                state.slots[slot].pending = true;
                // A load is on the path to the plugin's first call, so it goes
                // where that call goes: queued behind it, activation would
                // overtake the module and find nothing to instantiate.
                state.push(slot, Lane::Interactive, 0, Job::Load(spec));
            }
            // Unloading, evicting or answering a plugin the helper has never
            // seen has nothing to act on, and making a slot for it would keep
            // one for the rest of the helper's life.
            Message::Unload { plugin } => {
                if let Some(&slot) = state.index.get(&plugin) {
                    state.push(slot, Lane::Interactive, 0, Job::Unload);
                }
            }
            Message::Activate { id, plugin, load } => {
                let slot = state.slot_for(&plugin);
                // A module to give it: the load goes in the same mailbox, behind
                // whatever the plugin is doing and ahead of its activation.
                if let Some(spec) = load {
                    state.slots[slot].pending = true;
                    state.push(slot, Lane::Interactive, 0, Job::Load(spec));
                }
                state.push(slot, Lane::Interactive, id, Job::Activate);
            }
            Message::Deactivate { id, plugin } => {
                let slot = state.slot_for(&plugin);
                state.push(slot, Lane::Interactive, id, Job::Deactivate);
            }
            Message::Kick { plugin, timer } => {
                let slot = state.slot_for(&plugin);
                // A kick queued behind another joins it: one call says every
                // timer that fired since, each named once.
                let joined = state.slots[slot]
                    .background
                    .iter_mut()
                    .filter_map(Arc::get_mut)
                    .find_map(|task| match &mut task.job {
                        Job::Kick(timers) => Some(timers),
                        _ => None,
                    });
                match joined {
                    Some(timers) => {
                        if let Some(timer) = timer
                            && !timers.contains(&timer)
                        {
                            timers.push(timer);
                        }
                    }
                    None => state.push(
                        slot,
                        Lane::Background,
                        0,
                        Job::Kick(timer.into_iter().collect()),
                    ),
                }
            }
            Message::Event { id, plugin, events } => {
                let slot = state.slot_for(&plugin);
                state.push(slot, Lane::Background, id, Job::Event(events));
            }
            Message::Hook {
                id,
                chain,
                blockers,
                request,
            } => {
                // The parent orders a chain by dependencies and then by id; the
                // helper runs it in that order as one exchange, so the chain
                // holds every plugin in it rather than each waiting its turn.
                let mut slots = Vec::with_capacity(chain.len());
                for plugin in &chain {
                    slots.push(state.slot_for(plugin));
                }
                let Some(&owner) = slots.first() else {
                    return;
                };
                let lane = request.hook.budget().lane;
                let task = Task {
                    id,
                    lane,
                    slots: Occupied::Chain(slots),
                    job: Job::Hook(request, blockers),
                };
                state.push_task(owner, task);
            }
            Message::Command {
                id,
                plugin,
                command,
            } => {
                let slot = state.slot_for(&plugin);
                state.push(slot, Lane::Interactive, id, Job::Command(command));
            }
            Message::Invoke {
                id,
                plugin,
                function,
                args_base64,
            } => {
                let slot = state.slot_for(&plugin);
                state.push(
                    slot,
                    Lane::Interactive,
                    id,
                    Job::Invoke {
                        function,
                        args_base64,
                    },
                );
            }
            Message::Decorate {
                id,
                plugin,
                message,
                request,
            } => {
                let slot = state.slot_for(&plugin);
                let request = serde_json::to_value(request).unwrap_or(serde_json::Value::Null);
                // A drawing waits behind whatever the plugin is already doing,
                // in the background lane: the row shows plain until it comes.
                state.push(
                    slot,
                    Lane::Background,
                    id,
                    Job::Decorate { message, request },
                );
            }
            Message::Identity {
                id,
                plugin,
                request,
            } => {
                let slot = state.slot_for(&plugin);
                let server = request.server.clone();
                let person = request.person.clone();
                let request = serde_json::to_value(request).unwrap_or(serde_json::Value::Null);
                // One answer serves every row the person wrote, so it is worth
                // waiting behind other work for: the person is drawn as Icebreak
                // already knows them until it comes.
                state.push(
                    slot,
                    Lane::Background,
                    id,
                    Job::Identity {
                        person,
                        server,
                        request,
                    },
                );
            }
            Message::CodeBlock {
                id,
                plugin,
                request,
            } => {
                let slot = state.slot_for(&plugin);
                let block = request.block.clone();
                let text = request.text.clone();
                let request = serde_json::to_value(request).unwrap_or(serde_json::Value::Null);
                // Only the blocks on screen are asked about, and the answer is
                // kept by the block's own hash, so the same snippet twice is
                // one answer.
                state.push(
                    slot,
                    Lane::Background,
                    id,
                    Job::CodeBlock {
                        block,
                        text,
                        request,
                    },
                );
            }
            Message::DecorateMember {
                id,
                plugin,
                member,
                request,
            } => {
                let slot = state.slot_for(&plugin);
                let request = serde_json::to_value(request).unwrap_or(serde_json::Value::Null);
                // A badge is a nicety over a list that scrolls regardless, so it
                // waits in the background lane like a message's decoration.
                state.push(
                    slot,
                    Lane::Background,
                    id,
                    Job::DecorateMember { member, request },
                );
            }
            Message::Input { id, plugin, input } => {
                let slot = state.slot_for(&plugin);
                // A click is a person waiting on nothing: it is queued ahead of
                // a decoration because it is what the person just did, and it
                // is not in the background lane where a screenful of rows is.
                state.push(slot, Lane::Interactive, id, Job::Input { input });
            }
            Message::Return {
                plugin,
                call,
                answer,
            } => {
                let Some(&slot) = state.index.get(&plugin) else {
                    debug!(%plugin, "an answer arrived for a plugin the helper has never seen");
                    return;
                };
                let result = CallResult { call, answer };
                // Answers that arrive while the plugin is busy ride together:
                // one `ib_event` carries them all, rather than one guest call
                // each. Only an answer at the back of the lane is joined, so
                // nothing queued between two answers is overtaken.
                let joined = state.slots[slot]
                    .interactive
                    .back_mut()
                    .and_then(Arc::get_mut)
                    .and_then(|task| match &mut task.job {
                        Job::Return { results } => Some(results),
                        _ => None,
                    });
                match joined {
                    Some(results) => results.push(result),
                    None => state.push(
                        slot,
                        Lane::Interactive,
                        0,
                        Job::Return {
                            results: vec![result],
                        },
                    ),
                }
            }
            Message::Evict { plugin } => {
                if let Some(&slot) = state.index.get(&plugin) {
                    state.push(slot, Lane::Interactive, 0, Job::Evict);
                }
            }
        }
        let dropped = std::mem::take(&mut state.dropped);
        drop(state);
        self.work.notify_all();
        for task in &dropped {
            self.abandon(task);
        }
    }

    /// Queues the eviction a lowered budget wants, as work for a worker.
    ///
    /// The same mailbox and lane the parent's own `Evict` takes, but a job that
    /// is conditional: the victims were chosen under the state lock and a
    /// worker carries the drop out later, so the worker is the one that sees
    /// whether the instance may still go and whether the budget still needs it
    /// gone. This runs on the pipe loop, which must never touch the runtime.
    pub(super) fn queue_evict_for_limits(&self, plugin: &PluginId) {
        let mut state = lock(&self.state);
        let slot = state.slot_for(plugin);
        state.push(slot, Lane::Interactive, 0, Job::EvictIfIdle);
        drop(state);
        self.work.notify_all();
    }

    /// Records what a guest left a plugin waiting on.
    ///
    /// The runtime calls this from the thread running the guest, which is why
    /// the slot is looked up rather than assumed: a guest speaks for a plugin
    /// the scheduler has a mailbox for, and one that has none has nothing that
    /// could be evicted either.
    pub(super) fn waits(&self, plugin: &PluginId, wait: Wait) {
        let mut state = lock(&self.state);
        let Some(&slot) = state.index.get(plugin) else {
            return;
        };
        let slot = &mut state.slots[slot];
        match wait {
            Wait::Call(call) => slot.waiting.push(call),
            Wait::Timer(on) => slot.timer = on,
        }
    }

    /// Runs one task on this worker.
    pub(super) fn run(&self, task: &Task) {
        match &task.job {
            Job::Load(spec) => self.load(spec),
            Job::Unload => self.unload(task.owner()),
            Job::Evict => {
                let slot = task.owner();
                if self.is_live(slot) {
                    self.evict(slot);
                }
            }
            // A lowered budget's victim, checked against the world as it is
            // now rather than as it was when the victim was chosen, and
            // dropped in the same breath as the check.
            Job::EvictIfIdle => self.evict_for_limits(task.owner()),
            Job::Activate => self.activate(task.owner(), task.id),
            Job::Deactivate => self.deactivate(task.owner(), task.id),
            Job::Kick(timers) => self.kick(task.owner(), timers),
            Job::Event(events) => self.event(task, events),
            Job::Hook(request, blockers) => self.hook(task, request, blockers),
            Job::Command(command) => self.command(task, command),
            Job::Invoke {
                function,
                args_base64,
            } => self.invoke(task, function, args_base64),
            Job::Decorate { message, request } => self.decorate(task, message, request),
            Job::DecorateMember { member, request } => self.decorate_member(task, member, request),
            Job::Input { input } => self.input(task, input),
            Job::Identity {
                person,
                server,
                request,
            } => self.identity(task, person, server.as_deref(), request),
            Job::CodeBlock {
                block,
                text,
                request,
            } => self.code_block(task, block, text, request),
            Job::Return { results } => self.answer(task.owner(), results),
        }
    }

    // Everything below runs on a worker, with no lock held on the way in.

    /// Takes a module into the runtime. Loading instantiates nothing, so it
    /// isn't a status the page shows; a module that won't load is a fault.
    pub(super) fn load(&self, spec: &LoadSpec) {
        let slot = self.slot(&spec.plugin);
        let (result, late) = self.call(&[slot], slack(LOAD_BUDGET), |backend| {
            backend.load(spec.clone())
        });
        {
            let mut state = lock(&self.state);
            let entry = &mut state.slots[slot];
            entry.memory_pages = spec.memory_pages;
            entry.loaded = result.is_ok().then(|| spec.clone());
        }
        if late {
            self.discard(slot, deadline_fault("loading the module"), None);
        } else if let Err(fault) = result {
            self.discard(slot, fault, None);
        }
    }

    /// Runs a plugin's `ib_input`: what the person did with something it drew.
    ///
    /// Nothing is answered, so nothing is waited for. A plugin that doesn't
    /// write the export is skipped rather than called: the call would answer a
    /// fault the runtime can't tell from a trap, and discarding a good instance
    /// because it chose not to listen to clicks would be wrong.
    pub(super) fn input(&self, task: &Task, input: &icebreak_plugin_api::message::InputEvent) {
        let slot = task.owner();
        let plugin = self.id(slot);
        if self.ensure_active(slot).is_none() {
            return;
        }
        if !self.backend.has_export(&plugin, "ib_input") {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(input) else {
            return;
        };
        let (result, late) = self.call(&[slot], slack(INPUT_BUDGET), |backend| {
            backend.invoke(&plugin, "ib_input", &bytes)
        });
        match result {
            Ok(_) if late => self.discard(
                slot,
                deadline_fault("what a person did with what it drew"),
                None,
            ),
            Ok(_) => {}
            Err(fault) => self.discard(slot, fault, None),
        }
    }

    /// Drops a module and everything its instance held.
    pub(super) fn unload(&self, slot: usize) {
        let plugin = self.id(slot);
        self.backend.unload(&plugin);
        {
            let mut state = lock(&self.state);
            let entry = &mut state.slots[slot];
            entry.live = false;
            entry.waiting.clear();
            entry.pending = false;
            entry.loaded = None;
            // Timers belong to the parent and an eviction leaves them alone,
            // but a module leaving takes the record of them with it, and the
            // parent forgets them with the plugin.
            entry.timer = false;
        }
        self.status(slot, PluginStatus::Installed);
        self.check_empty();
    }
}
