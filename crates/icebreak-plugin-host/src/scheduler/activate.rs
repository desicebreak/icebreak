use super::*;

impl<B: Backend + 'static> Shared<B> {
    /// Instantiates and calls `ib_activate`, answering the parent's request.
    pub(super) fn activate(&self, slot: usize, id: u64) {
        // Before anything else: a parent that asks for an activation is a person
        // turning the plugin on again, and that is the one thing that lifts a
        // suspension. Without it the status stayed `suspended` for the life of
        // the helper — nothing on this side clears it — and every later attempt
        // was refused with the reason that caused it, which the parent counts
        // as another strike.
        self.resume(slot);
        lock(&self.state).slots[slot].pending = false;
        match self.ensure_active(slot) {
            Some(handoff) => {
                let pages = self
                    .memory_pages(slot)
                    .unwrap_or_else(|| self.cap_pages(slot));
                let _ = self.reply(
                    id,
                    &FromHelper::Activated {
                        plugin: self.plugin(slot),
                        state: handoff,
                        memory_pages: pages,
                    },
                );
            }
            None => {
                // The parent is waiting on this request, so it is always
                // answered: silence here would leave a send or a command
                // waiting on a page nobody is going to update.
                let _ = self.reply(
                    id,
                    &FromHelper::Fault {
                        plugin: self.plugin(slot),
                        fault: self.refusal(slot),
                    },
                );
            }
        }
    }

    /// Calls `ib_deactivate` and drops the instance, keeping its hand-off.
    pub(super) fn deactivate(&self, slot: usize, id: u64) {
        let plugin = self.id(slot);
        let live = self.is_live(slot);
        let mut handoff = None;
        let mut fault = None;
        if live {
            let (result, late) = self.call(&[slot], slack(DEACTIVATE_BUDGET), |backend| {
                backend.deactivate(&plugin)
            });
            match result {
                Ok(state) => handoff = state,
                Err(error) => fault = Some(error),
            }
            self.set_live(slot, false);
            if late {
                fault = Some(deadline_fault("deactivating"));
            }
        }
        let _ = self.reply(
            id,
            &FromHelper::Deactivated {
                plugin: self.plugin(slot),
                state: handoff,
            },
        );
        match fault {
            Some(fault) => self.discard(slot, fault, None),
            None if live => self.status(slot, PluginStatus::Enabled),
            None => {}
        }
    }

    /// Runs an instance again with nothing new, which resets its idle clock and
    /// lets a repeat timer's tick reach the guest as an empty batch.
    pub(super) fn kick(&self, slot: usize, timers: &[String]) {
        if self.ensure_active(slot).is_none() {
            return;
        }
        let plugin = self.id(slot);
        let batch = Events::new(&[], &[]).with_timers(timers.to_vec());
        let (result, late) = self.call(&[slot], slack(EVENT_BUDGET), |backend| {
            backend.event(&plugin, &batch)
        });
        if late {
            self.discard(slot, deadline_fault("a timer tick"), None);
            return;
        }
        if let Err(fault) = result {
            self.discard(slot, fault, None);
        }
    }

    /// Hands one batch of events to a guest.
    pub(super) fn event(&self, task: &Task, events: &Events) {
        let slot = task.owner();
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(
                task.id,
                &FromHelper::EventDone {
                    plugin: self.plugin(slot),
                },
            );
            return;
        }
        let plugin = self.id(slot);
        let (result, late) = self.call(&[slot], slack(EVENT_BUDGET), |backend| {
            backend.event(&plugin, events)
        });
        let _ = self.reply(
            task.id,
            &FromHelper::EventDone {
                plugin: self.plugin(slot),
            },
        );
        if late {
            self.discard(slot, deadline_fault("an event batch"), None);
        } else if let Err(fault) = result {
            self.discard(slot, fault, None);
        }
    }

    /// Runs a whole hook chain, one plugin at a time.
    ///
    /// Each plugin gets its own deadline and the chain has a whole-chain one:
    /// a plugin that hangs costs its own budget and the chain moves on with the
    /// subject as it was, and a chain whose time is spent stops where it is.
    /// That is what makes a plugin unable to hold the person waiting, and what
    /// makes the two budgets in the contract more than a sentence.
    pub(super) fn hook(&self, task: &Task, request: &HookRequest, blockers: &[PluginId]) {
        let mut run = HookRun::unchanged();
        let mut chain = Vec::with_capacity(task.slots.len());
        for &slot in task.slots.as_slice() {
            if self.ensure_active(slot).is_some() {
                chain.push((slot, self.id(slot)));
            } else {
                // A separate fault frame updates the plugin's status. The parent
                // also needs the failure on this request to enforce on_failure.
                run.failures.push((
                    self.plugin(slot),
                    Fault {
                        kind: FaultKind::ActivateFailed,
                        reason: "the interceptor could not start".into(),
                    },
                ));
            }
        }
        let budget = request.hook.budget();
        let per_plugin = Duration::from_millis(budget.per_plugin_ms);
        let whole = budget
            .chain_ms
            .map(|ms| Instant::now() + Duration::from_millis(ms));
        let mut asked = request.clone();
        // The plugin that held an upload (`hold`), if one did: the plugins
        // after it still see the file and may rename it, and the hold is its
        // whoever answered last.
        let mut holder: Option<PluginId> = None;
        for (index, (slot, plugin)) in chain.iter().enumerate() {
            // A plugin whose turn comes gets its whole budget, however little is
            // left of the chain's: it isn't the slow one, and the parent stops
            // waiting when the chain's time is up. Past that, none runs.
            if whole.is_some_and(|end| end <= Instant::now()) {
                debug!(%plugin, "a hook chain ran out of time before this plugin's turn");
                // The plugins whose turn never came are reported too: one whose
                // manifest says `on_failure: "block"` must not have the message
                // go out unchecked because the chain ran out before it.
                for (_, unreached) in &chain[index..] {
                    run.failures.push((
                        (**unreached).clone(),
                        Fault {
                            kind: FaultKind::Deadline,
                            reason: "the chain ran out of time before its turn".to_owned(),
                        },
                    ));
                }
                break;
            }
            let (answer, late) =
                self.call(&[*slot], per_plugin, |backend| backend.hook(plugin, &asked));
            if late {
                // The instance stopped wherever the cancel found it, so it is
                // thrown away; the chain goes on as if it had said nothing.
                let fault = deadline_fault("a hook");
                self.discard(*slot, fault.clone(), None);
                run.failures.push(((**plugin).clone(), fault));
                continue;
            }
            match answer {
                // The next plugin sees what this one produced, and the chain
                // answers with the last subject anyone produced: a later
                // plugin that leaves it alone doesn't take that back.
                Ok(HookOutcome::Changed(mut subject)) => {
                    if let icebreak_plugin_api::hook::HookSubject::Attachment(attachment) =
                        &mut subject
                    {
                        if attachment.hold && holder.is_none() {
                            holder = Some((**plugin).clone());
                        }
                        // A later plugin can't let go of another's hold.
                        attachment.hold |= holder.is_some();
                    }
                    // What Icebreak said of a draft (its locked emoji and
                    // stickers, the permissions) goes on as it said it, and a
                    // sticker may be taken out but not put in: the next
                    // plugin reads the same facts, whatever this one answered.
                    if let (
                        icebreak_plugin_api::hook::HookSubject::Draft(answer),
                        icebreak_plugin_api::hook::HookSubject::Draft(given),
                    ) = (&mut subject, &asked.subject)
                    {
                        answer.answered(given);
                    }
                    asked.subject = subject.clone();
                    run.outcome = Some(HookOutcome::Changed(subject));
                    run.by = Some((**plugin).clone());
                }
                // An optional filter cannot end a message chain before a
                // required one runs or discard a change already made.
                Ok(HookOutcome::Block { .. })
                    if matches!(
                        request.hook,
                        HookKind::MessagePreSend | HookKind::MessagePreEdit
                    ) && !blockers.contains(plugin) => {}
                Ok(block @ HookOutcome::Block { .. }) => {
                    run.outcome = Some(block);
                    run.by = Some((**plugin).clone());
                    break;
                }
                Ok(HookOutcome::Unchanged) => {}
                // A hook fails open: the next plugin sees the subject as it
                // was, because a plugin that trapped has no opinion on it.
                Err(fault) => {
                    self.discard(*slot, fault.clone(), None);
                    run.failures.push(((**plugin).clone(), fault));
                }
            }
        }
        // The hold is the holder's, unless a later plugin stopped the upload
        // outright: a block is named after the plugin that said it.
        if let Some(holder) = holder
            && !matches!(run.outcome, Some(HookOutcome::Block { .. }))
        {
            run.by = Some(holder);
        }
        let _ = self.reply(
            task.id,
            &FromHelper::HookDone {
                outcome: run.outcome.unwrap_or(HookOutcome::Unchanged),
                failures: run.failures,
                by: run.by,
            },
        );
    }

    /// Runs one command someone typed.
    pub(super) fn command(&self, task: &Task, command: &CommandInvocation) {
        let slot = task.owner();
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(
                task.id,
                &FromHelper::CommandDone {
                    plugin: self.plugin(slot),
                    outcome: CommandOutcome::Failed {
                        message: "the plugin isn't running".into(),
                    },
                },
            );
            return;
        }
        let plugin = self.id(slot);
        let (result, late) = self.call(&[slot], slack(COMMAND_BUDGET), |backend| {
            backend.command(&plugin, command)
        });
        let outcome = match &result {
            Ok(outcome) => outcome.clone(),
            Err(fault) => CommandOutcome::Failed {
                message: fault.reason.clone(),
            },
        };
        let _ = self.reply(
            task.id,
            &FromHelper::CommandDone {
                plugin: self.plugin(slot),
                outcome,
            },
        );
        match result {
            Ok(_) if late => self.discard(slot, deadline_fault("a command"), None),
            Ok(_) => {}
            Err(fault) => self.discard(slot, fault, None),
        }
    }

    /// Asks a plugin what it draws under a message on screen, and answers the
    /// parent with the tree or with nothing.
    ///
    /// The row is drawn plain while this runs: a decoration is worth a frame
    /// and not a wait, which is why the budget is the plan's 16 ms.
    pub(super) fn decorate(
        &self,
        task: &Task,
        message: &str,
        request: &icebreak_plugin_api::message::DecorateRequest,
    ) {
        let slot = task.owner();
        let plugin = self.id(slot);
        let nothing = || FromHelper::Decorated {
            plugin: plugin.as_ref().clone(),
            message: message.to_owned(),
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
        };
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        // An optional export: a plugin that doesn't write it answers nothing,
        // rather than trapping and taking a strike for not listening.
        if !self.backend.has_export(&plugin, "ib_decorate") {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        let Ok(bytes) = serde_json::to_vec(request) else {
            let _ = self.reply(task.id, &nothing());
            return;
        };
        let (result, late) = self.call(&[slot], slack(DECORATE_BUDGET), |backend| {
            backend.invoke(&plugin, "ib_decorate", &bytes)
        });
        let decoration = match &result {
            // An export that answered nothing, or answered `null`, draws
            // nothing: a decoration is optional, so an empty one is no fault.
            Ok(Some(answer)) => serde_json::from_slice::<serde_json::Value>(answer)
                .ok()
                .and_then(icebreak_plugin_api::message::Decoration::parse),
            Ok(None) => None,
            Err(_) => None,
        }
        .unwrap_or_default();
        let _ = self.reply(
            task.id,
            &FromHelper::Decorated {
                plugin: plugin.as_ref().clone(),
                message: message.to_owned(),
                tree: decoration.tree,
                hide: decoration.hide,
                hide_media: decoration.hide_media,
                blur_media: decoration.blur_media,
                blur_label: decoration.blur_label,
                collapse: decoration.collapse,
                hide_embeds: decoration.hide_embeds,
                annotation: decoration.annotation,
                marks: decoration.marks,
                author: decoration.author,
                pictures: decoration.pictures,
                tooltips: decoration.tooltips,
                emoji: decoration.emoji,
                replace: decoration.replace,
                reactions: decoration.reactions,
                hide_links: decoration.hide_links,
                sticker_links: decoration.sticker_links,
            },
        );
        match result {
            Ok(_) if late => self.discard(slot, deadline_fault("a message decoration"), None),
            Ok(_) => {}
            Err(fault) => self.discard(slot, fault, None),
        }
    }

    /// Asks a plugin how one person looks, and answers the parent with the
    /// answer or with nothing.
    ///
    /// The person is drawn as Icebreak already knows them while this runs, which
    /// is why the budget is 16 ms: the answer is kept by the parent and shown
    /// everywhere that person appears.
    pub(super) fn identity(
        &self,
        task: &Task,
        request: &icebreak_plugin_api::identity::IdentityRequest,
    ) {
        let person = request.person.as_str();
        let server = request.server.as_deref();
        let slot = task.owner();
        let plugin = self.id(slot);
        let nothing = || FromHelper::Identity {
            plugin: plugin.as_ref().clone(),
            person: person.to_owned(),
            server: server.map(str::to_owned),
            identity: None,
        };
        if self.ensure_active(slot).is_none() {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        // An optional export: a plugin that doesn't write it answers nothing,
        // rather than trapping and taking a strike for not listening.
        if !self.backend.has_export(&plugin, "ib_identity") {
            let _ = self.reply(task.id, &nothing());
            return;
        }
        let Ok(bytes) = serde_json::to_vec(request) else {
            let _ = self.reply(task.id, &nothing());
            return;
        };
        let (result, late) = self.call(&[slot], slack(IDENTITY_BUDGET), |backend| {
            backend.invoke(&plugin, "ib_identity", &bytes)
        });
        let identity = match &result {
            // An export that said nothing, or answered `null`, changes nothing:
            // an answer is optional, so an empty one is no fault.
            Ok(Some(answer)) => {
                serde_json::from_slice::<icebreak_plugin_api::identity::Identity>(answer).ok()
            }
            Ok(None) => None,
            Err(_) => None,
        };
        let _ = self.reply(
            task.id,
            &FromHelper::Identity {
                plugin: plugin.as_ref().clone(),
                person: person.to_owned(),
                server: server.map(str::to_owned),
                identity,
            },
        );
        match result {
            Ok(_) if late => self.discard(slot, deadline_fault("how someone looks"), None),
            Ok(_) => {}
            Err(fault) => self.discard(slot, fault, None),
        }
    }
}
