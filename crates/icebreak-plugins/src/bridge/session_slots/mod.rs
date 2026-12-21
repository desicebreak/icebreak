use super::*;

mod held_toast;

pub(super) use held_toast::*;

impl Session {
    /// Hands a plugin what the person did with something it drew, with
    /// `ib_input`: a menu row it added, a widget it drew, a notice of its that
    /// was closed.
    ///
    /// Nothing answers this, so it goes the way a timer's tick goes: with no id
    /// and nothing to expire. The interface changed when the person clicked, so
    /// waiting on a plugin here would only delay what already happened; a
    /// plugin that wants to be seen says so with a host call or by drawing
    /// again, which is the same thing it does everywhere else.
    pub(super) fn input(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        input: icebreak_plugin_api::message::InputEvent,
    ) {
        if let icebreak_plugin_api::message::InputEvent::Dismissed { slot } = &input
            && slot == Slot::Dialog.id()
        {
            let now = Instant::now();
            let closed = self.dialog_dismissed.entry(plugin.clone()).or_default();
            closed.retain(|at| now.duration_since(*at) < DIALOG_DISMISSALS_WINDOW);
            closed.push_back(now);
        }
        self.activate(shared, plugin);
        let message = ToHelper::Input {
            plugin: plugin.clone(),
            input,
        };
        self.send_message(&message, FrameKind::Request);
    }

    /// Why `plugin` can't open a dialog now, if it can't: the person closed
    /// its last one under [`DIALOG_REOPEN_PAUSE`] ago, or closed
    /// [`DIALOG_DISMISSALS`] of them inside a minute, and no click of theirs
    /// stands behind this one. A dialog is modal and `ui.open_dialog` needs no
    /// gesture, so without this a plugin could put one back the moment it was
    /// closed and hold the window; with it, Escape always wins. A plugin whose
    /// widget the person just used, or whose command they typed, is answering
    /// them and opens as before.
    fn dialog_refused(&mut self, shared: &Shared, plugin: &PluginId) -> Option<String> {
        if shared.has_gesture(plugin) {
            return None;
        }
        let closed = self.dialog_dismissed.get_mut(plugin)?;
        let now = Instant::now();
        closed.retain(|at| now.duration_since(*at) < DIALOG_DISMISSALS_WINDOW);
        if closed.len() >= DIALOG_DISMISSALS {
            return Some(format!(
                "you closed this plugin's dialog {DIALOG_DISMISSALS} times in a minute, so it                  can't open another until you click something of its own"
            ));
        }
        let last = closed.back()?;
        (now.duration_since(*last) < DIALOG_REOPEN_PAUSE).then(|| {
            format!(
                "you just closed this plugin's dialog: another needs a click of yours, or {}                  seconds",
                DIALOG_REOPEN_PAUSE.as_secs()
            )
        })
    }

    /// Draws a tree in a slot, or says why the interface has no place for it.
    ///
    /// Nothing here reaches the interface at once: a drawing joins the frame
    /// that is being gathered, so a plugin that draws on every event still costs
    /// one update per frame.
    ///
    /// `parts` are the names the plugin's manifest gives what it draws: the tree
    /// is drawn as the one it asks for, or the first its slot has.
    pub(super) fn paint_slot(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        parts: &[PartDecl],
        request: SetSlot,
    ) -> HostReturn {
        self.paint_slot_about(shared, plugin, parts, request, None)
    }

    /// [`Self::paint_slot`], with what the tree is about: a dialog's subject.
    pub(super) fn paint_slot_about(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        parts: &[PartDecl],
        request: SetSlot,
        subject: Option<String>,
    ) -> HostReturn {
        self.paint_slot_locked(shared, plugin, parts, request, subject, false)
    }

    /// [`Self::paint_slot_about`] for a dialog the person can't close
    /// (`lock`), which the caller checked `ui.lock` for.
    pub(super) fn paint_slot_locked(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        parts: &[PartDecl],
        request: SetSlot,
        subject: Option<String>,
        lock: bool,
    ) -> HostReturn {
        if request.slot == Slot::Dialog.id()
            && let Some(reason) = self.dialog_refused(shared, plugin)
        {
            return HostReturn::Denied { reason };
        }
        let Some(slot) = Slot::from_id(&request.slot) else {
            let named: Vec<&str> = Slot::ALL
                .into_iter()
                .filter(|slot| {
                    !matches!(
                        slot,
                        Slot::Message | Slot::ChannelRows | Slot::Tabs | Slot::Column
                    )
                })
                .map(Slot::id)
                .collect();
            return HostReturn::Denied {
                reason: format!(
                    "Icebreak has no slot called `{}`; the slots are {}",
                    request.slot,
                    named.join(", ")
                ),
            };
        };
        if slot == Slot::Message {
            return HostReturn::Denied {
                reason: "what a plugin draws under a message isn't a slot: it answers \
                         `message.decorate` with a tree for each message it decorates"
                    .to_owned(),
            };
        }
        if slot == Slot::ChannelRows {
            return HostReturn::Denied {
                reason: "the channel list's rows take marks, not a tree: `ui.mark_row` puts \
                         badges, a tooltip or buttons on one, under `channels.decorate`"
                    .to_owned(),
            };
        }
        if slot == Slot::Tabs {
            return HostReturn::Denied {
                reason: "the tab strip takes tabs, not a tree: `ui.set_tabs` lists them, under \
                         `ui.modify`"
                    .to_owned(),
            };
        }
        if slot == Slot::Column {
            return HostReturn::Denied {
                reason: "the column by the rail takes entries, not a tree: `ui.set_column` \
                         lists them, under `ui.modify`"
                    .to_owned(),
            };
        }
        let mut tree = match icebreak_plugins_ui::ui::Tree::parse_within(
            &request.tree.to_string(),
            slot.limits(),
        ) {
            Ok(tree) => tree,
            Err(reason) => {
                return HostReturn::Denied {
                    reason: format!("the tree can't be drawn: {reason}"),
                };
            }
        };
        tree.part = match icebreak_plugins_ui::ui::part_id(
            plugin.as_str(),
            parts,
            slot,
            request.part.as_deref(),
        ) {
            Ok(part) => part,
            Err(reason) => {
                return HostReturn::Denied {
                    reason: format!("the tree can't be drawn: {reason}"),
                };
            }
        };
        let person = request
            .person
            .filter(|person| !person.is_empty() && person.len() <= 512);
        if person.is_some() && !slot.per_person() {
            return HostReturn::Denied {
                reason: format!(
                    "`person` names whose profile a tree is for, in `profile.badges` and \
                     `profile.section`; `{}` is drawn once for everyone",
                    slot.id()
                ),
            };
        }
        tree.subject = if slot.per_person() {
            person
        } else {
            subject.filter(|subject| !subject.is_empty() && subject.len() <= 512)
        };
        tree.lock = lock && slot == Slot::Dialog;
        self.painting.queue(
            Instant::now(),
            slots::Output::SetSlot {
                plugin: plugin.to_string(),
                slot,
                tree,
            },
        );
        answered(SlotDrawn::yes())
    }

    /// Takes a plugin's tree out of a slot.
    pub(super) fn clear_paint(
        &mut self,
        plugin: &PluginId,
        slot: &str,
        person: Option<String>,
    ) -> HostReturn {
        let Some(slot) = Slot::from_id(slot) else {
            return HostReturn::Denied {
                reason: format!("Icebreak has no slot called `{slot}`"),
            };
        };
        if slot == Slot::Message {
            return HostReturn::Denied {
                reason: "a decoration goes away by answering `message.decorate` with no tree \
                         for that message"
                    .to_owned(),
            };
        }
        if slot == Slot::ChannelRows {
            return HostReturn::Denied {
                reason: "a row's mark goes with `ui.clear_rows`".to_owned(),
            };
        }
        if slot == Slot::Tabs {
            return HostReturn::Denied {
                reason: "the strip goes with `ui.clear_tabs`".to_owned(),
            };
        }
        if slot == Slot::Column {
            return HostReturn::Denied {
                reason: "the column goes with `ui.clear_column`".to_owned(),
            };
        }
        self.painting.queue(
            Instant::now(),
            slots::Output::ClearSlot {
                plugin: plugin.to_string(),
                slot,
                subject: person.filter(|_| slot.per_person()),
            },
        );
        answered(SlotDrawn::yes())
    }

    /// A toast of its own (`ui.toast`): its words as the tree's one text cell,
    /// its picture an image cell before it (so the window fetches it as it
    /// fetches any plugin picture), and the rest of what the plugin gave as
    /// the tree's [`ToastCard`](icebreak_plugins_ui::ui::ToastCard). It is the plugin's
    /// drawing in the toast slot named by its `key`, or by a new name, so it
    /// joins the plugin's other toasts rather than replacing them.
    pub(super) fn paint_toast(
        &mut self,
        plugin: &PluginId,
        parts: &[PartDecl],
        request: Line,
        person: Option<icebreak_plugin_api::event::PersonView>,
    ) -> HostReturn {
        let fresh = {
            let toasts = &mut self.painting.toasts;
            move || {
                *toasts += 1;
                format!("n:{toasts}")
            }
        };
        match toast_output(plugin, parts, request, person, fresh) {
            Ok(output) => {
                self.painting.queue(Instant::now(), output);
                answered(SlotDrawn::yes())
            }
            Err(refused) => refused,
        }
    }

    /// A toast another plugin gates (`toast_pre_show`) is held while the
    /// chain answers, and drawn, changed or dropped as it says; one nobody
    /// gates, or the gating plugin's own, is drawn at once. The caller is
    /// answered as if drawn either way: whether another plugin let its toast
    /// through is not its business.
    pub(super) fn toast_or_hold(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        parts: &[PartDecl],
        request: Line,
        person: Option<icebreak_plugin_api::event::PersonView>,
    ) -> HostReturn {
        let chain: Vec<PluginId> = shared
            .registry()
            .chain(HookKind::ToastPreShow)
            .into_iter()
            .filter(|gate| gate != plugin)
            .collect();
        if chain.is_empty() {
            return self.paint_toast(plugin, parts, request, person);
        }
        // What can't be drawn is refused now, not after the chain.
        if let Err(refused) = toast_output(plugin, parts, request.clone(), person.clone(), || {
            String::new()
        }) {
            return refused;
        }
        let toast = HeldToast {
            plugin: plugin.clone(),
            request,
            person,
        };
        let pending = toast.pending();
        let id = shared.hold_toast(toast);
        let budget = HookKind::ToastPreShow.budget();
        let held = HeldSend {
            id,
            draft: Draft {
                room: String::new(),
                body: String::new(),
                reply_to: None,
                attachments: Vec::new(),
                reply_ping: None,
                ..Default::default()
            },
            hook: HookKind::ToastPreShow,
            chain,
            deadline: Instant::now()
                + Duration::from_millis(budget.chain_ms.unwrap_or(budget.per_plugin_ms)),
            switcher: None,
        };
        self.hold(
            shared,
            held,
            HookRequest {
                hook: HookKind::ToastPreShow,
                subject: HookSubject::Toast(pending),
            },
        );
        answered(SlotDrawn::yes())
    }
}

/// A toast of one plugin, held while the plugins that gate toasts answer.
pub(super) struct HeldToast {
    pub(super) plugin: PluginId,
    pub(super) request: Line,
    pub(super) person: Option<icebreak_plugin_api::event::PersonView>,
}
