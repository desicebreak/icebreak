use super::*;

impl<B: Backend + 'static> Shared<B> {
    /// Asks a plugin to colour one code block, and answers the parent with the
    /// spans it gave or with nothing.
    ///
    /// The block is drawn plain while this runs, which is what it looked like
    /// anyway: colours are worth a frame and not a wait.
    pub(super) fn code_block(
        &self,
        task: &Task,
        request: &icebreak_plugin_api::code::CodeBlockRequest,
    ) {
        let block = request.block.as_str();
        let text = request.text.as_str();
        let slot = task.owner();
        let plugin = self.id(slot);
        let nothing = || FromHelper::CodeBlock {
            plugin: plugin.as_ref().clone(),
            block: block.to_owned(),
            spans: None,
        };
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        // An optional export: a plugin that doesn't write it answers nothing,
        // rather than trapping and taking a strike for not listening.
        if !self.backend.has_export(&plugin, "ib_code_block") {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        let Ok(bytes) = serde_json::to_vec(request) else {
            let _ = self.reply(task.id, &nothing());
            return;
        };
        let (result, late) = self.call(&[slot], slack(CODE_BLOCK_BUDGET), |backend| {
            backend.invoke(&plugin, "ib_code_block", &bytes)
        });
        let spans = match &result {
            // An export that answered nothing, or answered `null`, colours
            // nothing: an answer is optional, so an empty one is no fault.
            Ok(Some(answer)) => {
                serde_json::from_slice::<Vec<icebreak_plugin_api::code::Span>>(answer)
                    .ok()
                    .filter(|spans| icebreak_plugin_api::code::fits(text, spans))
            }
            Ok(None) => None,
            Err(_) => None,
        };
        let _ = self.reply(
            task.id,
            &FromHelper::CodeBlock {
                plugin: plugin.as_ref().clone(),
                block: block.to_owned(),
                spans,
            },
        );
        match result {
            Ok(_) if late => self.discard(slot, deadline_fault("a code block's colours"), None),
            Ok(_) => {}
            Err(fault) => self.discard(slot, fault, None),
        }
    }

    pub(super) fn decorate_member(
        &self,
        task: &Task,
        member: &str,
        request: &icebreak_plugin_api::message::DecorateMemberRequest,
    ) {
        let slot = task.owner();
        let plugin = self.id(slot);
        let nothing = || FromHelper::MemberDecorated {
            plugin: plugin.as_ref().clone(),
            member: member.to_owned(),
            badge: None,
        };
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        // An optional export: a plugin that doesn't write it answers nothing,
        // rather than trapping and taking a strike for not listening.
        if !self.backend.has_export(&plugin, "ib_member_decorate") {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        let Ok(bytes) = serde_json::to_vec(request) else {
            let _ = self.reply(task.id, &nothing());
            return;
        };
        let (result, late) = self.call(&[slot], slack(DECORATE_BUDGET), |backend| {
            backend.invoke(&plugin, "ib_member_decorate", &bytes)
        });
        let badge = match &result {
            // An export that answered nothing draws no badge, which is what a
            // plugin that doesn't badge this person answers.
            Ok(Some(answer)) => serde_json::from_slice::<serde_json::Value>(answer)
                .ok()
                .filter(|badge| !badge.is_null()),
            Ok(None) => None,
            Err(_) => None,
        };
        let _ = self.reply(
            task.id,
            &FromHelper::MemberDecorated {
                plugin: plugin.as_ref().clone(),
                member: member.to_owned(),
                badge,
            },
        );
        match result {
            Ok(_) if late => self.discard(slot, deadline_fault("a member badge"), None),
            Ok(_) => {}
            Err(fault) => self.discard(slot, fault, None),
        }
    }

    /// Calls one export of one plugin for another: what `plugin.call` asked the
    /// parent for, run where the callee's instance is.
    pub(super) fn invoke(&self, task: &Task, function: &str, args_base64: &str) {
        let slot = task.owner();
        // The ABI's own exports are the host's to call. A dependent calling
        // `ib_event` could hand the callee forged host answers, and one
        // calling `ib_activate` or `_start` could run its setup again.
        if !callable(function) {
            let _ = self.reply(
                task.id,
                &FromHelper::Invoked {
                    answer_base64: None,
                    fault: Some(Fault {
                        kind: FaultKind::BadAnswer,
                        reason: format!("`{function}` is the plugin API's own export, not one another plugin may call"),
                    }),
                },
            );
            return;
        }
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(
                task.id,
                &FromHelper::Invoked {
                    answer_base64: None,
                    fault: Some(self.refusal(slot)),
                },
            );
            return;
        }
        let Some(args) = base64::decode(args_base64) else {
            let _ = self.reply(
                task.id,
                &FromHelper::Invoked {
                    answer_base64: None,
                    fault: Some(Fault {
                        kind: FaultKind::BadAnswer,
                        reason: format!("the arguments of `{function}` weren't base64"),
                    }),
                },
            );
            return;
        };
        let plugin = self.id(slot);
        let (result, late) = self.call(&[slot], slack(INVOKE_BUDGET), |backend| {
            backend.invoke(&plugin, function, &args)
        });
        let answer = match result {
            Ok(bytes) => (bytes.map(|bytes| base64::encode(&bytes)), None),
            Err(fault) => (None, Some(fault)),
        };
        let _ = self.reply(
            task.id,
            &FromHelper::Invoked {
                answer_base64: answer.0,
                fault: answer.1,
            },
        );
        if late {
            self.discard(slot, deadline_fault("a call from another plugin"), None);
        }
    }

    /// Hands a guest the answers the parent sent for calls it made earlier.
    pub(super) fn answer(&self, slot: usize, results: &[CallResult]) {
        // Each call is settled whether or not the instance that asked is still
        // there, and by its own id: the parent also answers posts, which no
        // instance was ever held for, so anything else would release a hold that
        // belongs to a call still out.
        {
            let mut state = lock(&self.state);
            let entry = &mut state.slots[slot];
            for result in results {
                if let Some(at) = entry
                    .waiting
                    .iter()
                    .position(|&pending| pending == result.call)
                {
                    entry.waiting.swap_remove(at);
                }
            }
        }
        if !self.is_live(slot) {
            // The instance stopped at an arbitrary point and was discarded since
            // it asked; there is nobody left to tell.
            debug!("an answer arrived for a call no live instance has");
            return;
        }
        let plugin = self.id(slot);
        let (result, late) = self.call(&[slot], slack(EVENT_BUDGET), |backend| {
            backend.answer(&plugin, results)
        });
        if late {
            self.discard(slot, deadline_fault("an answer"), None);
        } else if let Err(fault) = result {
            self.discard(slot, fault, None);
        }
    }

    // Instances, admissions and evictions.

    /// Instantiates the plugin if it isn't up; `Some(state)` is the hand-off the
    /// last `ib_deactivate` left, and `None` means it can't be run.
    pub(super) fn ensure_active(&self, slot: usize) -> Option<Option<String>> {
        let (plugin, suspended, live, loaded) = {
            let state = lock(&self.state);
            let entry = &state.slots[slot];
            (
                entry.id.clone(),
                matches!(entry.status, PluginStatus::Suspended { .. }),
                entry.live,
                entry.loaded.is_some(),
            )
        };
        if suspended {
            return None;
        }
        if live {
            return Some(None);
        }
        if !loaded {
            // The parent sent work for a plugin it never loaded, which is a bug
            // there rather than a strike here.
            debug!(%plugin, "no module is loaded for this plugin; the work is dropped");
            return None;
        }
        if !self.admit(slot) {
            return None;
        }
        let (result, late) = self.call(&[slot], slack(START_BUDGET), |backend| {
            backend.activate(&plugin)
        });
        if late {
            self.discard(slot, deadline_fault("activating"), None);
            return None;
        }
        match result {
            Ok(handoff) => {
                self.set_live(slot, true);
                self.status(slot, PluginStatus::Active);
                Some(handoff)
            }
            Err(fault) => {
                self.discard(slot, fault, None);
                None
            }
        }
    }

    /// Whether one more instance of this plugin's cap fits in the helper's
    /// budget — the live one, which the person may have lowered or raised with
    /// [`Scheduler::set_limits`]. Over it, the least recently used idle
    /// instance is evicted; if there is none, the activation is refused with a
    /// fault the parent shows, naming the budget in force.
    pub(super) fn admit(&self, slot: usize) -> bool {
        let wanted = u64::from(self.cap_pages(slot)) * PAGE_BYTES;
        loop {
            let (budget, victim) = {
                let mut state = lock(&self.state);
                let mut used = 0u64;
                let mut victim: Option<(usize, Instant)> = None;
                for (index, entry) in state.slots.iter().enumerate() {
                    if !entry.live {
                        continue;
                    }
                    used += u64::from(entry.memory_pages) * PAGE_BYTES;
                    if index == slot || entry.busy || !entry.unheld() || entry.has_work() {
                        continue;
                    }
                    if victim.is_none_or(|(_, at)| entry.last_call < at) {
                        victim = Some((index, entry.last_call));
                    }
                }
                if used + wanted <= state.budget_bytes {
                    // Reserve the cap before the backend call. Another worker
                    // admitting a different plugin must see it in `used` now,
                    // not only after this activation returns.
                    state.slots[slot].live = true;
                    return true;
                }
                let victim = victim.map(|(index, _)| index);
                if let Some(victim) = victim {
                    // Reserve this drop too, so two workers cannot select the
                    // same idle instance and count its room twice. Keeping the
                    // victim busy until the backend drop returns also stops its
                    // queued work from activating a fresh instance that this
                    // same drop could then take away. The backend call itself
                    // still happens outside the lock in `evict`.
                    state.slots[victim].live = false;
                    state.slots[victim].busy = true;
                }
                (state.budget_bytes, victim)
            };
            match victim {
                Some(victim) => self.evict_reserved(victim),
                None => {
                    let fault = Fault {
                        kind: FaultKind::ActivateFailed,
                        reason: format!(
                            "the helper's {} MiB of plugin memory is taken",
                            budget >> 20
                        ),
                    };
                    // Full memory is the helper's limit, not this plugin's
                    // doing, so it is reported without a strike.
                    self.status(
                        slot,
                        PluginStatus::Faulted {
                            reason: fault.reason.clone(),
                            memory_pages: self.cap_pages(slot),
                        },
                    );
                    self.report(&FromHelper::Fault {
                        plugin: self.plugin(slot),
                        fault,
                    });
                    return false;
                }
            }
        }
    }

    /// Drops a lowered budget's victim, if the world still wants it gone.
    ///
    /// Both halves of the question are asked against the live state in one
    /// critical section: the eligibility [`State::over_budget`] chose the
    /// victim by — live, with nothing a guest is waiting on and no work in its
    /// mailbox — and whether the live caps still exceed the live budget at
    /// all. Another drop may already have made room, or the person may have
    /// raised the budget since the victim was chosen; then the eviction is not
    /// needed and nothing happens. A queued victim is never dropped to meet a
    /// number that is already met.
    ///
    /// A drop both checks allow is committed in that same critical section, by
    /// clearing the instance before the lock goes. That is what makes the
    /// check and the drop one step: work that arrives after it finds a slot
    /// that is not live and takes the ordinary path to a fresh instance
    /// through `ensure_active`, and no admission can count a cap that is
    /// already logically dead. The runtime is told outside the state lock, as
    /// every backend call is.
    ///
    /// The task asking holds its plugin busy by its own claim and has taken
    /// itself out of the mailbox already, so neither says anything here; what
    /// this sees is what arrived since the choice — a host call a guest is now
    /// waiting on, a timer, work queued behind this very task — and each of
    /// those keeps the instance. Work that ran and left no hold and no queue
    /// behind it doesn't: the instance is as idle as the choice found it.
    pub(super) fn evict_for_limits(&self, slot: usize) {
        let plugin = {
            let mut state = lock(&self.state);
            let entry = &state.slots[slot];
            let eligible = entry.live && entry.unheld() && !entry.has_work();
            let used: u64 = state
                .slots
                .iter()
                .filter(|entry| entry.live)
                .map(|entry| u64::from(entry.memory_pages) * PAGE_BYTES)
                .sum();
            if !eligible || used <= state.budget_bytes {
                return;
            }
            let entry = &mut state.slots[slot];
            entry.pending = false;
            entry.live = false;
            Arc::clone(&entry.id)
        };
        self.backend.evict(&plugin);
        self.usage_moved(slot);
        self.status(slot, PluginStatus::Enabled);
        self.check_empty();
    }

    /// Drops an instance because it has been idle, which is how its guest
    /// memory comes back: WebAssembly can't shrink.
    pub(super) fn evict(&self, slot: usize) {
        lock(&self.state).slots[slot].pending = false;
        self.drop_instance(slot);
        self.status(slot, PluginStatus::Enabled);
        self.check_empty();
    }

    /// Finishes an eviction whose dead-and-busy reservation was made under the
    /// state lock. The backend call stays outside that lock; only after it has
    /// returned may queued work claim the slot and activate a fresh instance.
    pub(super) fn evict_reserved(&self, slot: usize) {
        self.evict(slot);
        lock(&self.state).slots[slot].busy = false;
        self.work.notify_all();
        // `evict` saw the reservation as busy. Check again after releasing it
        // so a watchdog eviction with no queued work can still finish the helper.
        self.check_empty();
    }

    /// Discards an instance that stopped at an arbitrary point: a trap, an
    /// out-of-memory, a deadline. It re-instantiates on its next trigger, and
    /// enough faults inside the window suspend it for the session.
    pub(super) fn discard(&self, slot: usize, fault: Fault, reply: Option<u64>) {
        self.drop_instance(slot);
        let (suspended, status) = {
            let mut state = lock(&self.state);
            let now = Instant::now();
            let window = Duration::from_millis(limits::STRIKE_WINDOW_MS);
            let entry = &mut state.slots[slot];
            entry.strikes.retain(|at| now.duration_since(*at) < window);
            entry.strikes.push_back(now);
            let suspended = entry.strikes.len() as u32 >= limits::MAX_STRIKES;
            let status = if suspended {
                PluginStatus::Suspended {
                    reason: fault.reason.clone(),
                }
            } else {
                PluginStatus::Faulted {
                    reason: fault.reason.clone(),
                    memory_pages: entry.memory_pages,
                }
            };
            entry.status = status.clone();
            (suspended, status)
        };
        self.report(&FromHelper::Status {
            plugin: self.plugin(slot),
            status,
        });
        let reported = FromHelper::Fault {
            plugin: self.plugin(slot),
            fault,
        };
        match reply {
            Some(id) => {
                let _ = self.reply(id, &reported);
            }
            None => self.report(&reported),
        }
        if suspended {
            self.suspend(slot);
        }
        self.check_empty();
    }

    /// Stops a plugin for the session. Work already queued is answered as
    /// failed, so the parent isn't left waiting on a reply that will never come.
    pub(super) fn suspend(&self, slot: usize) {
        let abandoned: Vec<Arc<Task>> = {
            let mut state = lock(&self.state);
            let entry = &mut state.slots[slot];
            let mut abandoned: Vec<Arc<Task>> = entry.interactive.drain(..).collect();
            abandoned.extend(entry.background.drain(..));
            entry.queued = false;
            entry.overflowing = false;
            abandoned
        };
        for task in abandoned {
            self.abandon(&task);
        }
    }
}
