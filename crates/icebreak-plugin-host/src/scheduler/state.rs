use super::*;

impl State {
    pub(super) fn new(idle_after: Duration, budget_bytes: u64) -> Self {
        State {
            slots: Vec::new(),
            index: HashMap::new(),
            ready: VecDeque::new(),
            running: Vec::with_capacity(2),
            serial: 0,
            idle_after,
            budget_bytes,
            stopping: false,
            dropped: Vec::new(),
        }
    }

    /// The instances a lower budget has no room for, least recently used first,
    /// and only those that may go.
    ///
    /// The eligibility is the one admission's victims have: a busy instance,
    /// one a guest is waiting on, one holding a timer or with work in its
    /// mailbox is not dropped to meet a number, and the helper stays over
    /// budget for as long as only such instances are in the way. The choice is
    /// one moment's view, and a worker checks each victim again where it drops
    /// it — against the holds, the work and the budget the world has then: the
    /// world moves between here and there.
    pub(super) fn over_budget(&self) -> Vec<PluginId> {
        let cap = |slot: &Slot| u64::from(slot.memory_pages) * PAGE_BYTES;
        let mut used: u64 = self.slots.iter().filter(|slot| slot.live).map(cap).sum();
        let mut victims = Vec::new();
        let mut taken = vec![false; self.slots.len()];
        while used > self.budget_bytes {
            let victim = self
                .slots
                .iter()
                .enumerate()
                .filter(|(index, slot)| {
                    slot.live && !taken[*index] && !slot.busy && slot.unheld() && !slot.has_work()
                })
                .min_by_key(|(_, slot)| slot.last_call)
                .map(|(index, slot)| (index, cap(slot)));
            let Some((index, bytes)) = victim else {
                break;
            };
            taken[index] = true;
            used -= bytes;
            victims.push((*self.slots[index].id).clone());
        }
        victims
    }

    /// The slot for a plugin, making one if it is new.
    pub(super) fn slot_for(&mut self, plugin: &PluginId) -> usize {
        if let Some(&slot) = self.index.get(plugin) {
            return slot;
        }
        let slot = self.slots.len();
        self.slots.push(Slot::new(plugin.clone()));
        self.index.insert(plugin.clone(), slot);
        slot
    }

    /// Queues a single-plugin task.
    pub(super) fn push(&mut self, slot: usize, lane: Lane, id: u64, job: Job) {
        self.push_task(
            slot,
            Task {
                id,
                lane,
                slots: Occupied::One(slot),
                job,
            },
        );
    }

    /// Queues a task and makes sure its mailbox is in the rotation.
    pub(super) fn push_task(&mut self, slot: usize, task: Task) {
        let entry = &mut self.slots[slot];
        let task = Arc::new(task);
        match task.lane {
            Lane::Interactive => entry.interactive.push_back(task),
            Lane::Background => {
                if entry.background.len() >= BACKGROUND_CAP
                    && let Some(oldest) = entry
                        .background
                        .iter()
                        .position(|task| task.job.droppable())
                    && let Some(dropped) = entry.background.remove(oldest)
                {
                    if !entry.overflowing {
                        entry.overflowing = true;
                        warn!(
                            plugin = %entry.id,
                            "a plugin's background work is past {BACKGROUND_CAP} jobs; the oldest are answered as nothing until it catches up"
                        );
                    }
                    self.dropped.push(dropped);
                }
                entry.background.push_back(task);
            }
        }
        let first = !entry.queued;
        entry.queued = true;
        if first {
            self.ready.push_back(slot);
        }
    }

    /// The next claimable task: interactive work first, whoever queued it, then
    /// background work from a plugin's own place in the rotation.
    pub(super) fn claim(&mut self, take_background: bool) -> Option<Arc<Task>> {
        loop {
            // A fault can empty a mailbox while its plugin is in the rotation.
            if let Some(position) = self
                .ready
                .iter()
                .position(|&slot| !self.slots[slot].has_work())
            {
                if let Some(slot) = self.ready.remove(position) {
                    self.slots[slot].queued = false;
                }
                continue;
            }
            for lane in [Lane::Interactive, Lane::Background] {
                if lane == Lane::Background && !take_background {
                    return None;
                }
                let mut chosen = None;
                for position in 0..self.ready.len() {
                    let slot = self.ready[position];
                    let Some(head) = self.slots[slot].head() else {
                        continue;
                    };
                    if head.lane != lane {
                        continue;
                    }
                    // A chain holds every plugin in it, so it waits until all
                    // of them are free.
                    if head
                        .slots
                        .as_slice()
                        .iter()
                        .any(|&busy| self.slots[busy].busy)
                    {
                        continue;
                    }
                    chosen = Some(position);
                    break;
                }
                let Some(position) = chosen else {
                    continue;
                };
                let slot = self.ready.remove(position)?;
                let task = self.slots[slot].pop()?;
                for &busy in task.slots.as_slice() {
                    self.slots[busy].busy = true;
                }
                let entry = &mut self.slots[slot];
                entry.queued = entry.has_work();
                if entry.queued {
                    self.ready.push_back(slot);
                }
                return Some(task);
            }
            return None;
        }
    }
}

/// Whether one plugin may call `function` on another through `plugin.call`:
/// anything but the exports the host drives and the module's start-up code.
pub fn callable(function: &str) -> bool {
    !(function.is_empty() || function.starts_with("ib_") || function.starts_with('_'))
}
