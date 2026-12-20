use super::*;

impl Slots {
    pub fn new(names: Vec<PluginName>) -> Self {
        Self {
            names,
            ..Self::default()
        }
    }

    pub fn names(&self) -> &[PluginName] {
        &self.names
    }

    /// Adds the plugins not already named, at the end, so what is drawn keeps
    /// its plugin: a tree is held by its plugin's place in the list. A plugin
    /// turned off keeps its place, with nothing drawn, and gets it back when it
    /// is turned on again. True when one was added.
    pub fn add_names(&mut self, names: impl IntoIterator<Item = PluginName>) -> bool {
        let before = self.names.len();
        for name in names {
            match self.names.iter_mut().find(|known| known.id == name.id) {
                // A rename in an update shows from now on.
                Some(known) => known.name = name.name,
                None => self.names.push(name),
            }
        }
        self.names.len() != before
    }

    pub(super) fn index(&self, plugin: &str) -> Option<usize> {
        self.names.iter().position(|name| name.id == plugin)
    }

    /// Says which plugins are off where the person is now (`scopes.rs`): what
    /// they draw is kept and doesn't show until the person is somewhere they
    /// run. True when that changed, which counts as a change of every slot.
    pub fn set_off_here(&mut self, plugins: &[&str]) -> bool {
        let mut off: Vec<usize> = plugins
            .iter()
            .filter_map(|plugin| self.index(plugin))
            .collect();
        off.sort_unstable();
        if off == self.off_here {
            return false;
        }
        self.off_here = off;
        for slot in Slot::ALL {
            self.changes[slot as usize] += 1;
        }
        self.hidden_changed = true;
        true
    }

    /// Whether a plugin is off where the person is now.
    pub fn is_off_here(&self, plugin: &str) -> bool {
        self.index(plugin)
            .is_some_and(|plugin| self.off_here.contains(&plugin))
    }

    /// Whether what a plugin draws in a slot shows where the person is: its
    /// settings page shows wherever they are.
    pub(super) fn shows(&self, plugin: usize, slot: Slot) -> bool {
        slot == Slot::SettingsPage || !self.off_here.contains(&plugin)
    }

    /// Shows a plugin's tree in a slot, in place of its last one there.
    /// False when nothing changed: the same tree, or a plugin not enabled.
    /// A slot of buttons keeps only its buttons (a menu's, its toggles too).
    pub fn set(&mut self, plugin: &str, slot: Slot, mut tree: Tree) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        if slot.buttons_only() {
            let mut kept = 0;
            for row in &mut tree.rows {
                row.cells.retain(|cell| {
                    // A menu's rows may be toggles too: a row with a
                    // checkbox, as Icebreak's own menus have.
                    let button = cell.kind == super::super::ui::Kind::Button
                        || (matches!(slot, Slot::MenuMessage | Slot::MenuUser)
                            && cell.kind == super::super::ui::Kind::Toggle);
                    kept += usize::from(button);
                    button && kept <= slot.buttons_each()
                });
            }
            tree.rows.retain(|row| !row.cells.is_empty());
        }
        let place = self.drawn.iter().position(|drawn| {
            drawn.plugin == plugin
                && drawn.slot == slot
                && (!slot.keyed() || drawn.tree.subject == tree.subject)
        });
        match place {
            Some(place) if *self.drawn[place].tree == tree => return false,
            Some(place) => self.drawn[place].tree = Arc::new(tree),
            None => {
                self.drawn.push(Drawn {
                    plugin,
                    slot,
                    tree: Arc::new(tree),
                });
                // A plugin keeps the people it drew for last (its last
                // toasts); the one with no person, its drawing for everyone
                // else, always stays.
                if slot.keyed() {
                    let mine = |drawn: &Drawn| {
                        drawn.plugin == plugin && drawn.slot == slot && drawn.tree.subject.is_some()
                    };
                    if self.drawn.iter().filter(|drawn| mine(drawn)).count() > slot.most_keyed()
                        && let Some(oldest) = self.drawn.iter().position(mine)
                    {
                        self.drawn.remove(oldest);
                    }
                }
            }
        }
        self.changes[slot as usize] += 1;
        true
    }

    /// [`Self::clear`], or for a profile slot one person's drawing alone (in
    /// the toast slot, one toast).
    pub fn clear_for(&mut self, plugin: &str, slot: Slot, subject: Option<&str>) -> bool {
        let Some(subject) = subject.filter(|_| slot.keyed()) else {
            return self.clear(plugin, slot);
        };
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let before = self.drawn.len();
        self.drawn.retain(|drawn| {
            !(drawn.plugin == plugin
                && drawn.slot == slot
                && drawn.tree.subject.as_deref() == Some(subject))
        });
        let cleared = self.drawn.len() != before;
        if cleared {
            self.changes[slot as usize] += 1;
        }
        cleared
    }

    /// What plugins draw on one person's profile in a profile slot: each
    /// plugin's drawing for them, else its drawing with no person, in the order
    /// the plugins first drew there, as many as the slot shows.
    pub fn drawn_for<'a>(&'a self, slot: Slot, person: &str) -> Vec<&'a Drawn> {
        let mut plugins: Vec<usize> = Vec::new();
        for drawn in self.drawn.iter().filter(|drawn| drawn.slot == slot) {
            if !plugins.contains(&drawn.plugin) && self.shows(drawn.plugin, slot) {
                plugins.push(drawn.plugin);
            }
        }
        plugins
            .into_iter()
            .filter_map(|plugin| {
                let theirs = self
                    .drawn
                    .iter()
                    .filter(|drawn| drawn.plugin == plugin && drawn.slot == slot);
                theirs
                    .clone()
                    .find(|drawn| drawn.tree.subject.as_deref() == Some(person))
                    .or_else(|| theirs.clone().find(|drawn| drawn.tree.subject.is_none()))
            })
            .take(slot.most_plugins())
            .collect()
    }

    /// Takes a plugin's tree out of a slot; false when it had none there.
    pub fn clear(&mut self, plugin: &str, slot: Slot) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let before = self.drawn.len();
        self.drawn
            .retain(|drawn| !(drawn.plugin == plugin && drawn.slot == slot));
        let cleared = self.drawn.len() != before;
        if cleared {
            self.changes[slot as usize] += 1;
        }
        cleared
    }

    /// What plugins draw in a slot, in the order they first drew there, as
    /// many as it shows at once ([`Slot::most_plugins`]).
    pub fn drawn(&self, slot: Slot) -> impl Iterator<Item = &Drawn> {
        self.drawn
            .iter()
            .filter(move |drawn| drawn.slot == slot && self.shows(drawn.plugin, slot))
            .take(slot.most_plugins())
    }

    /// One plugin's tree in a slot, shown or waiting.
    pub fn drawn_by(&self, plugin: &str, slot: Slot) -> Option<&Drawn> {
        let plugin = self.index(plugin)?;
        self.drawn
            .iter()
            .find(|drawn| drawn.plugin == plugin && drawn.slot == slot)
    }

    /// Everything plugins draw in slots, shown or waiting, for the slot
    /// inspector.
    pub fn all_drawn(&self) -> &[Drawn] {
        &self.drawn
    }

    /// Whether any plugin draws in `slot`: what a surface asks before it
    /// builds anything for plugins, so a window without them pays one test.
    pub fn any(&self, slot: Slot) -> bool {
        self.drawn
            .iter()
            .any(|drawn| drawn.slot == slot && self.shows(drawn.plugin, slot))
    }

    /// The slot a plugin's named part is drawn in, by its id
    /// (`<plugin-id>/<name>`), or `None` while no tree of that name is shown:
    /// how the application knows which of a plugin's parts is on screen.
    pub fn part(&self, id: &str) -> Option<Slot> {
        let named = |tree: &Tree| tree.part.as_deref() == Some(id);
        self.drawn
            .iter()
            .find(|drawn| named(&drawn.tree))
            .map(|drawn| drawn.slot)
            .or_else(|| {
                self.decorations
                    .iter()
                    .any(|kept| kept.tree.as_deref().is_some_and(named))
                    .then_some(Slot::Message)
            })
    }

    /// Takes away everything one plugin drew: its trees in every slot, and
    /// what it drew under messages, which is what disabling, suspending or
    /// uninstalling it does. False when it drew nothing.
    ///
    /// An instance evicted for being idle keeps its trees: it is still enabled,
    /// and the next time it runs it draws them again or doesn't.
    pub fn forget(&mut self, plugin: &str) -> bool {
        let Some(index) = self.index(plugin) else {
            return false;
        };
        let mut changed = false;
        for slot in Slot::ALL {
            let before = self.drawn.len();
            self.drawn
                .retain(|drawn| !(drawn.plugin == index && drawn.slot == slot));
            if self.drawn.len() != before {
                self.changes[slot as usize] += 1;
                changed = true;
            }
        }
        // Its marks on places are its own, as a slot's tree is.
        changed |= self.places.clear(index, None, None);
        changed |= self.prefs.forget(index);
        // What it marked in the channel list is its own, as a slot's tree is,
        // so it goes with the plugin and not with a change of where it runs.
        changed |= self.clear_rows(plugin, None);
        self.forget_decorations(plugin) || changed
    }

    /// Takes away what a plugin drew under messages and the badges it gave
    /// people, and keeps the trees it drew in slots: what changing where it
    /// runs does, since the rows are asked about again and its slots are its
    /// own to draw.
    pub fn forget_decorations(&mut self, plugin: &str) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let mut changed = false;
        let kept: VecDeque<Decoration> = self
            .decorations
            .iter()
            .filter(|kept| kept.plugin != plugin)
            .cloned()
            .collect();
        if kept.len() != self.decorations.len() {
            let gone: Vec<String> = self
                .decorations
                .iter()
                .filter(|kept| kept.plugin == plugin)
                .map(|kept| kept.message.clone())
                .collect();
            self.decorations = kept;
            // What it hid goes with it: a row it alone hid comes back, and a
            // row another plugin still filters keeps what that one asked.
            for message in &gone {
                self.note_hidden(message);
            }
            self.decorated.extend(gone);
            self.changes[Slot::Message as usize] += 1;
            changed = true;
        }
        let before = self.badges.len();
        if self.badges.iter().any(|kept| kept.plugin == plugin) {
            let gone: Vec<String> = self
                .badges
                .iter()
                .filter(|kept| kept.plugin == plugin)
                .map(|kept| kept.member.clone())
                .collect();
            self.badges.retain(|kept| kept.plugin != plugin);
            self.badged.extend(gone);
            self.changes[Slot::ProfileBadges as usize] += 1;
            changed = true;
        }
        debug_assert!(before >= self.badges.len());
        changed
    }

    /// Takes everything away, which is what an install, an uninstall or a roll
    /// back does: the instances that drew it are gone, and what is drawn next
    /// comes from the code the store holds now.
    pub fn clear_all(&mut self) -> bool {
        let drawn = !self.drawn.is_empty();
        let decorated = !self.decorations.is_empty();
        let badged = !self.badges.is_empty();
        let placed = self.places.clear_all() | self.prefs.clear_all();
        if !drawn && !decorated && !badged && self.rows.is_empty() {
            return placed;
        }
        self.drawn.clear();
        self.rows.clear();
        self.row_count = 0;
        if !self.hidden.is_empty() {
            self.hidden.clear();
            self.hidden_changed = true;
        }
        self.badged
            .extend(self.badges.drain(..).map(|gone| gone.member));
        self.decorated
            .extend(self.decorations.drain(..).map(|gone| gone.message));
        for slot in Slot::ALL {
            self.changes[slot as usize] += 1;
        }
        true
    }

    /// How many times a slot changed, for the UI to tell whether to show it
    /// again.
    pub fn changes(&self, slot: Slot) -> u64 {
        self.changes[slot as usize]
    }

    /// Draws a plugin's tree under a message, or takes it away; false when
    /// nothing changed.
    pub fn decorate(
        &mut self,
        plugin: &str,
        message: &str,
        tree: Option<Tree>,
        hide: Hidden,
    ) -> bool {
        self.decorate_with(plugin, message, tree, hide, Inline::default())
    }

    /// [`Self::decorate`], with a line under the text and styles over its
    /// words as well.
    pub fn decorate_with(
        &mut self,
        plugin: &str,
        message: &str,
        tree: Option<Tree>,
        hide: Hidden,
        inline: Inline,
    ) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let place = self
            .decorations
            .iter()
            .position(|kept| kept.plugin == plugin && kept.message == message);
        let old = place.and_then(|place| self.decorations.remove(place));
        let tree = tree.map(Arc::new);
        // Nothing to draw and nothing hidden is not an entry: a plugin that
        // answered nothing leaves the row as it was.
        if tree.is_none() && hide.none() && inline.is_empty() {
            if old.is_none() {
                return false;
            }
        } else {
            let unchanged = old.as_ref().is_some_and(|old| {
                old.hide == hide.row
                    && old.hide_media == hide.media
                    && old.blur_media == hide.blur
                    && old.hide_embeds == hide.embeds
                    && old.collapse == hide.collapse
                    && old.tree == tree
                    && *old.inline == inline
            });
            let (tree, inline) = match old.filter(|_| unchanged) {
                Some(old) => (old.tree, old.inline),
                None => (tree, Arc::new(inline)),
            };
            self.decorations.push_back(Decoration {
                message: message.to_owned(),
                plugin,
                tree,
                hide: hide.row,
                hide_media: hide.media,
                blur_media: hide.blur,
                hide_embeds: hide.embeds,
                collapse: hide.collapse,
                inline,
            });
            if self.decorations.len() > DECORATIONS {
                // The least recent one goes, and what it hid with it: the row
                // it filters is one the timeline draws again.
                if let Some(gone) = self.decorations.pop_front() {
                    self.note_hidden(&gone.message);
                    self.decorated.push(gone.message);
                }
            }
            if unchanged {
                return false;
            }
        }
        // The row's share of what's hidden is summed again from the kept
        // decorations, so the timeline's lookup for it stays one map read.
        self.note_hidden(message);
        self.decorated.push(message.to_owned());
        self.changes[Slot::Message as usize] += 1;
        true
    }

    /// Takes away what plugins answered about one message, which is what an
    /// edit does: the decoration was made for the message's old text, so it
    /// goes and the row is drawn plain until the plugins are asked again. The
    /// message is reported as changed, so the UI draws its row again; asking
    /// again is the caller's, which is what makes a decoration follow an edit
    /// while the row stays on screen.
    pub fn forget_message(&mut self, message: &str) -> bool {
        let before = self.decorations.len();
        self.decorations.retain(|kept| kept.message != message);
        if self.decorations.len() == before {
            return false;
        }
        // What they hid goes with what they drew: the message is another one
        // now, and the row it filtered is drawn as it is until it's answered
        // for again.
        self.note_hidden(message);
        self.decorated.push(message.to_owned());
        self.changes[Slot::Message as usize] += 1;
        true
    }

    /// Every decoration kept, of every message: what the window reads a
    /// card's pictures from.
    pub fn all_decorations(&self) -> impl Iterator<Item = &Decoration> {
        self.decorations.iter()
    }
}
