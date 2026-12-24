use super::*;

impl<B: Backend + 'static> Shared<B> {
    /// Lifts a suspension, for an activation the parent asked for.
    ///
    /// The strikes go with it: they were the price of the failures that stopped
    /// the plugin, and a plugin a person turned back on is one that starts with
    /// a clean account. There is no message that carries a strike count, so the
    /// parent's own idea of the plugin is the status it is told here — `enabled`
    /// first, so a row that said `suspended` says why it isn't any more — and the
    /// `active` or `faulted` that follows the activation.
    pub(super) fn resume(&self, slot: usize) {
        let lifted = {
            let mut state = lock(&self.state);
            let entry = &mut state.slots[slot];
            let suspended = matches!(entry.status, PluginStatus::Suspended { .. });
            if suspended {
                entry.status = PluginStatus::Enabled;
                entry.strikes.clear();
            }
            suspended
        };
        if lifted {
            self.status(slot, PluginStatus::Enabled);
        }
    }

    /// Answers a task the scheduler will never run.
    pub(super) fn abandon(&self, task: &Task) {
        let slot = task.owner();
        let plugin = self.plugin(slot);
        let suspended = "the plugin is suspended".to_string();
        match &task.job {
            Job::Activate => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::Fault {
                        plugin,
                        fault: Fault {
                            kind: FaultKind::ActivateFailed,
                            reason: suspended,
                        },
                    },
                );
            }
            Job::Deactivate => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::Deactivated {
                        plugin,
                        state: None,
                    },
                );
            }
            Job::Event(..) => {
                let _ = self.reply(task.id, &FromHelper::EventDone { plugin });
            }
            Job::Invoke { function, .. } => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::Invoked {
                        answer_base64: None,
                        fault: Some(Fault {
                            kind: FaultKind::Trap,
                            reason: format!("`{function}` wasn't called: {suspended}"),
                        }),
                    },
                );
            }
            Job::Command(_) => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::CommandDone {
                        plugin,
                        outcome: CommandOutcome::Failed { message: suspended },
                    },
                );
            }
            Job::Hook(..) => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::HookDone {
                        outcome: HookOutcome::Unchanged,
                        failures: task
                            .slots
                            .as_slice()
                            .iter()
                            .map(|&slot| {
                                (
                                    self.plugin(slot),
                                    Fault {
                                        kind: FaultKind::ActivateFailed,
                                        reason: suspended.clone(),
                                    },
                                )
                            })
                            .collect(),
                        by: None,
                    },
                );
            }
            // A decoration that never runs leaves the row plain, which is what
            // it looked like while the plugin was asked.
            Job::Decorate { message, .. } => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::Decorated {
                        plugin,
                        message: message.clone(),
                        tree: None,
                        hide: false,
                        hide_media: false,
                        blur_media: false,
                        blur_label: String::new(),
                        collapse: false,
                        hide_embeds: false,
                        annotation: None,
                        marks: None,
                        author: None,
                        pictures: None,
                        tooltips: None,
                        emoji: None,
                        replace: None,
                        reactions: None,
                        hide_links: None,
                        sticker_links: None,
                    },
                );
            }
            // A person nobody answered about is drawn as Icebreak already knows
            // them.
            Job::Identity { request } => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::Identity {
                        plugin,
                        person: request.person.clone(),
                        server: request.server.clone(),
                        identity: None,
                    },
                );
            }
            // A block nobody coloured is drawn plain, which is what it looked
            // like while the plugin was asked.
            Job::CodeBlock { request } => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::CodeBlock {
                        plugin,
                        block: request.block.clone(),
                        spans: None,
                    },
                );
            }
            // A badge that never runs leaves the name as it was drawn.
            Job::DecorateMember { member, .. } => {
                let _ = self.reply(
                    task.id,
                    &FromHelper::MemberDecorated {
                        plugin,
                        member: member.clone(),
                        badge: None,
                    },
                );
            }
            // Nothing answers an input, a load, an unload, a tick, an eviction
            // or an answer: there is no one waiting on any of them.
            Job::Load(_)
            | Job::Unload
            | Job::Evict
            | Job::EvictIfIdle
            | Job::Kick(_)
            | Job::Input { .. }
            | Job::Return { .. } => {}
        }
    }

    /// Tells the run loop to finish once no instance and no work is left: the
    /// helper is disposable, and the parent starts a new one on the next
    /// activation.
    pub(super) fn check_empty(&self) {
        let empty = {
            let state = lock(&self.state);
            !state.slots.is_empty()
                && !state
                    .slots
                    .iter()
                    .any(|slot| slot.live || slot.has_work() || slot.busy || slot.pending)
                && state.running.is_empty()
        };
        if empty {
            self.waker.finish();
        }
    }

    // The one place a backend call is made, with the deadline it must fit in.

    /// Runs one backend call while the watchdog holds its deadline. The flag is
    /// whether the deadline passed, in which case the instance is discarded
    /// later: it stopped wherever the cancel found it.
    ///
    /// The cancel triggers are taken before the call starts, because the
    /// watchdog must reach a guest that is inside a call and holding its own
    /// plugin's lock: that is the whole reason they exist.
    pub(super) fn call<T>(
        &self,
        slots: &[usize],
        budget: Duration,
        call: impl FnOnce(&B) -> T,
    ) -> (T, bool) {
        // The names first, so the state lock is released before the backend's.
        // The deadline is stamped once the call has the backend, not before:
        // a call queued behind another's backend lock hasn't started, and
        // charging it for the wait would fault a plugin that never ran.
        let plugins: Vec<_> = slots.iter().map(|&slot| self.id(slot)).collect();
        let clock = Arc::new(crate::backend::answers::Clock::default());
        // Registered before the backend is asked for, so a worker waiting its
        // turn is visible to the watchdog and the other worker gets a look in.
        let serial = {
            let mut state = lock(&self.state);
            state.serial += 1;
            let serial = state.serial;
            state.running.push(Running {
                serial,
                deadline: None,
                fired: false,
                triggers: Triggers::none(),
                clock: clock.clone(),
                budget,
                worker: None,
            });
            serial
        };
        let mut triggers = Triggers::none();
        for plugin in &plugins {
            if let Some(token) = self.backend.cancel_handle(plugin) {
                triggers.push(token);
            }
        }
        // The clock starts here, with nothing left to wait for but the plugin's
        // own lock.
        let worker = ThreadClock::current();
        let started = Instant::now();
        let deadline = started + budget;
        {
            let mut state = lock(&self.state);
            if let Some(running) = state.running.iter_mut().find(|r| r.serial == serial) {
                running.triggers = triggers;
                running.deadline = Some(deadline);
                running.worker = worker;
            }
        }
        self.watch.notify_all();
        // The host calls the guest makes may wait for their answers up to this
        // deadline, and no further; the time they hold it is kept on the clock
        // and isn't the guest's.
        let value = crate::backend::answers::within(deadline, Some(clock), || call(&self.backend));
        let running = {
            let mut state = lock(&self.state);
            state
                .running
                .iter()
                .position(|r| r.serial == serial)
                .map(|index| state.running.remove(index))
        };
        let spent = running
            .as_ref()
            .and_then(|running| running.worker.as_ref())
            .map_or_else(|| started.elapsed(), ThreadClock::used);
        self.charge(slots, spent);
        match running {
            Some(running) => {
                if running.fired {
                    // Fired once more now that the worker is back. A cancel the
                    // runtime had nowhere to put — the deadline passed before the
                    // guest was inside the call — was dropped there, and this is
                    // the cheapest way to say "stop" to an instance that is about
                    // to be discarded anyway rather than only throwing it away.
                    for trigger in running.triggers.as_slice() {
                        trigger();
                    }
                }
                (value, running.fired)
            }
            None => (value, false),
        }
    }

    /// Adds the processor time a call took to its plugins, split evenly
    /// between a hook chain's, and tells the parent each one's totals and
    /// memory at most once a second. A call inside that second is told by the
    /// watchdog when the second is up.
    pub(super) fn charge(&self, slots: &[usize], spent: Duration) {
        if slots.is_empty() {
            return;
        }
        let share = spent / slots.len() as u32;
        let mut due = Vec::new();
        let mut later = false;
        {
            let mut state = lock(&self.state);
            let now = Instant::now();
            for &slot in slots {
                let Some(entry) = state.slots.get_mut(slot) else {
                    continue;
                };
                entry.cpu += share;
                entry.calls += 1;
                if entry
                    .cpu_told
                    .is_none_or(|told| now.duration_since(told) >= USAGE_EVERY)
                {
                    entry.cpu_told = Some(now);
                    entry.usage_untold = false;
                    due.push((PluginId::clone(&entry.id), entry.cpu, entry.calls));
                } else {
                    later |= !entry.usage_untold;
                    entry.usage_untold = true;
                }
            }
        }
        if later {
            self.watch.notify_all();
        }
        self.tell_usage(due);
    }

    /// Tells the parent these plugins' totals, each with its memory now.
    pub(super) fn tell_usage(&self, due: Vec<(PluginId, Duration, u64)>) {
        for (plugin, cpu, calls) in due {
            let memory_bytes = self.backend.memory_bytes(&plugin);
            self.report(&FromHelper::Usage {
                plugin,
                cpu_micros: u64::try_from(cpu.as_micros()).unwrap_or(u64::MAX),
                calls,
                memory_bytes,
            });
        }
    }

    /// Something about a plugin's usage moved outside a call, as its instance
    /// going: the watchdog tells the parent within the second.
    pub(super) fn usage_moved(&self, slot: usize) {
        if let Some(entry) = lock(&self.state).slots.get_mut(slot) {
            entry.usage_untold = true;
        }
        self.watch.notify_all();
    }

    /// Fires a deadline that has passed.
    ///
    /// The triggers were taken when the call started, so the watchdog needs no
    /// lock the call is holding and the cancel reaches the guest mid-call, which
    /// is the only moment it matters. They stay with the entry rather than being
    /// consumed, because a single fire can be swallowed: the runtime drops a
    /// cancel aimed at a call it isn't handing yet, and the guest then runs to
    /// the 30 s backstop while the parent gave up long ago. The watchdog fires
    /// again until the worker's call comes back and removes the entry.
    pub(super) fn fire(&self, serial: u64) {
        // Fired with the state lock held: the entry is the only thing that says
        // the call is still out, and a fire that landed after it went would
        // cancel whatever that plugin does next.
        let mut state = lock(&self.state);
        let Some(running) = state.running.iter_mut().find(|r| r.serial == serial) else {
            return;
        };
        // Looked at again: a host call may have held the guest since the
        // watchdog found it overdue, and a held guest isn't the one being late.
        let now = Instant::now();
        if running.clock.is_held() || running.due(now).is_none_or(|due| due > now) {
            return;
        }
        running.fired = true;
        for trigger in running.triggers.as_slice() {
            trigger();
        }
    }

    // Small helpers that keep the call sites readable.

    /// The slot for a plugin, making one if the parent named a plugin the
    /// scheduler hasn't seen: its mailbox exists before its module does, so work
    /// that arrives first still keeps its order.
    pub(super) fn slot(&self, plugin: &PluginId) -> usize {
        let mut state = lock(&self.state);
        state.slot_for(plugin)
    }

    pub(super) fn id(&self, slot: usize) -> Arc<PluginId> {
        lock(&self.state).slots[slot].id.clone()
    }

    pub(super) fn plugin(&self, slot: usize) -> PluginId {
        (*self.id(slot)).clone()
    }

    pub(super) fn is_live(&self, slot: usize) -> bool {
        lock(&self.state).slots[slot].live
    }

    pub(super) fn set_live(&self, slot: usize, live: bool) {
        let mut state = lock(&self.state);
        let entry = &mut state.slots[slot];
        entry.live = live;
        if !live {
            entry.waiting.clear();
        }
    }

    pub(super) fn cap_pages(&self, slot: usize) -> u32 {
        lock(&self.state).slots[slot].memory_pages
    }

    pub(super) fn memory_pages(&self, slot: usize) -> Option<u32> {
        self.backend.memory_pages(&self.id(slot))
    }

    pub(super) fn last_fault(&self, slot: usize) -> Option<Fault> {
        match &lock(&self.state).slots[slot].status {
            PluginStatus::Faulted { reason, .. } => Some(Fault {
                kind: FaultKind::ActivateFailed,
                reason: reason.clone(),
            }),
            PluginStatus::Suspended { reason } => Some(Fault {
                kind: FaultKind::ActivateFailed,
                reason: reason.clone(),
            }),
            _ => None,
        }
    }

    /// Why an activation didn't happen, in words a person can read.
    pub(super) fn refusal(&self, slot: usize) -> Fault {
        self.last_fault(slot).unwrap_or_else(|| Fault {
            kind: FaultKind::ActivateFailed,
            reason: "no module is loaded for this plugin".into(),
        })
    }

    pub(super) fn drop_instance(&self, slot: usize) {
        let plugin = self.id(slot);
        self.backend.evict(&plugin);
        self.set_live(slot, false);
        // Its memory went with it.
        self.usage_moved(slot);
    }

    pub(super) fn status(&self, slot: usize, status: PluginStatus) {
        {
            let mut state = lock(&self.state);
            state.slots[slot].status = status.clone();
        }
        self.report(&FromHelper::Status {
            plugin: self.plugin(slot),
            status,
        });
    }

    pub(super) fn report(&self, report: &FromHelper) {
        if let Err(error) = self.outbox.report(report) {
            warn!(%error, "a report never reached Icebreak");
        }
    }

    pub(super) fn reply(&self, id: u64, report: &FromHelper) -> bool {
        // A task with no id is one nothing pairs with: an event batch the parent
        // sent to be delivered, or a timer's tick.
        if id == 0 {
            return false;
        }
        match self.outbox.reply(id, report) {
            Ok(()) => true,
            Err(error) => {
                warn!(%error, "an answer never reached Icebreak");
                false
            }
        }
    }
}
