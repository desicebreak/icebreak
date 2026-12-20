use super::*;

impl Slots {
    /// The patterns plugins give message times in (`ui.time_options`).
    pub fn time_options(&self) -> Option<crate::prefs::TimeOptions> {
        self.prefs.time(&self.off_here)
    }

    /// The `:` suggestions plugins offer, each with its plugin's name.
    pub fn plugin_suggestions(
        &self,
    ) -> impl Iterator<Item = (&PluginName, &crate::prefs::Suggestion)> {
        self.prefs
            .suggestions(&self.off_here)
            .filter_map(|(plugin, suggestion)| Some((self.names.get(plugin)?, suggestion)))
    }

    /// The spoilers plugins asked to show (`messages.reveal_spoilers`), by
    /// room and message, which the window takes once.
    pub fn take_reveals(&mut self) -> Vec<(String, Option<String>)> {
        self.prefs.take_reveals()
    }

    /// The folders plugins asked the rail to open or close (`ui.open_folder`),
    /// for the window to take once.
    pub fn take_folder_acts(&mut self) -> Vec<(String, bool)> {
        self.prefs.take_folder_acts()
    }

    /// How many times what plugins ask of Icebreak's surfaces changed.
    pub fn pref_changes(&self) -> u64 {
        self.prefs.changes()
    }

    pub(super) fn mark_place(
        &mut self,
        plugin: &str,
        kind: crate::places::PlaceKind,
        id: &str,
        mark: Option<crate::places::PlaceMark>,
    ) -> bool {
        self.index(plugin)
            .is_some_and(|plugin| self.places.mark(plugin, kind, id, mark))
    }

    pub(super) fn clear_places(
        &mut self,
        plugin: &str,
        kind: Option<crate::places::PlaceKind>,
        id: Option<&str>,
    ) -> bool {
        self.index(plugin)
            .is_some_and(|plugin| self.places.clear(plugin, kind, id))
    }

    /// Puts a plugin's mark on a row of the channel list, or on someone's row
    /// under a voice channel, in place of its last one there; `None`, or a
    /// mark of nothing, takes it away. False when nothing changed, or when the
    /// list holds [`ROW_MARKS`] marks already and this is a new one.
    pub fn mark_row(
        &mut self,
        plugin: &str,
        room: &str,
        person: Option<&str>,
        mark: Option<RowMark>,
    ) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let mark = mark.filter(|mark| !mark.is_empty());
        let marks = self.rows.entry(room.to_owned()).or_default();
        let place = marks
            .iter()
            .position(|kept| kept.plugin == plugin && kept.person.as_deref() == person);
        let changed = match (place, mark) {
            (Some(place), Some(mark)) if marks[place].mark == mark => false,
            (Some(place), Some(mark)) => {
                marks[place].mark = mark;
                true
            }
            (Some(place), None) => {
                marks.remove(place);
                self.row_count -= 1;
                true
            }
            (None, Some(mark)) if self.row_count < ROW_MARKS => {
                marks.push(Marked {
                    plugin,
                    person: person.map(str::to_owned),
                    mark,
                });
                self.row_count += 1;
                true
            }
            (None, _) => false,
        };
        if self.rows.get(room).is_some_and(Vec::is_empty) {
            self.rows.remove(room);
        }
        if changed {
            self.changes[Slot::ChannelRows as usize] += 1;
        }
        changed
    }

    /// Takes away what a plugin marked on one room's row and the people under
    /// it, or on every row with `None`; false when it had marked none.
    pub fn clear_rows(&mut self, plugin: &str, room: Option<&str>) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let before = self.row_count;
        for (id, marks) in &mut self.rows {
            if room.is_none_or(|room| room == id) {
                let had = marks.len();
                marks.retain(|kept| kept.plugin != plugin);
                self.row_count -= had - marks.len();
            }
        }
        self.rows.retain(|_, marks| !marks.is_empty());
        if self.row_count == before {
            return false;
        }
        self.changes[Slot::ChannelRows as usize] += 1;
        true
    }

    /// What plugins put on a room's row (`person` none) or on someone's row
    /// under it, in the order they first marked it, each with its plugin's
    /// name; a plugin turned off here marks nothing.
    pub fn row_marks<'a>(
        &'a self,
        room: &str,
        person: Option<&'a str>,
    ) -> impl Iterator<Item = (&'a PluginName, &'a RowMark)> {
        self.rows
            .get(room)
            .into_iter()
            .flatten()
            .filter(move |kept| {
                kept.person.as_deref() == person && !self.off_here.contains(&kept.plugin)
            })
            .filter_map(|kept| Some((self.names.get(kept.plugin)?, &kept.mark)))
    }

    /// Whether a plugin keeps a room's row, or someone's row under it, out of
    /// the channel list.
    pub fn row_hidden(&self, room: &str, person: Option<&str>) -> bool {
        self.row_marks(room, person).any(|(_, mark)| mark.hidden)
    }

    /// Where a plugin sorts a room's row, the first plugin's that orders it.
    pub fn row_order(&self, room: &str) -> Option<i32> {
        self.row_marks(room, None).find_map(|(_, mark)| mark.order)
    }

    /// The name a plugin shows for a room's or a category's row, the first
    /// plugin's that renames it.
    pub fn row_name(&self, room: &str) -> Option<&str> {
        self.row_marks(room, None)
            .find_map(|(_, mark)| mark.name.as_deref())
    }

    /// The words a plugin puts under a DM's name, the first plugin's.
    pub fn row_line(&self, room: &str) -> Option<&str> {
        self.row_marks(room, None)
            .find_map(|(_, mark)| mark.line.as_deref())
    }

    /// The colour a plugin draws a row's or a category's name in, the first
    /// plugin's that colours it.
    pub fn row_colour(&self, room: &str) -> Option<u32> {
        self.row_marks(room, None).find_map(|(_, mark)| mark.colour)
    }

    /// Whether a plugin draws a room's row as a muted channel's.
    pub fn row_muted(&self, room: &str) -> bool {
        self.row_marks(room, None).any(|(_, mark)| mark.muted)
    }

    /// The heading a plugin groups a DM's row under, the first plugin's.
    pub fn row_section(&self, room: &str) -> Option<&str> {
        self.row_marks(room, None)
            .find_map(|(_, mark)| mark.section.as_deref())
    }

    /// The colour a plugin draws the heading of `section` in, the first
    /// mark naming one.
    pub fn section_colour(&self, section: &str) -> Option<u32> {
        self.rows.values().flatten().find_map(|kept| {
            (kept.mark.section.as_deref() == Some(section) && !self.off_here.contains(&kept.plugin))
                .then_some(kept.mark.section_colour)
                .flatten()
        })
    }

    /// Whether any plugin groups DMs under headings of its own.
    pub fn sections_rows(&self) -> bool {
        self.rows
            .values()
            .flatten()
            .any(|kept| kept.mark.section.is_some() && !self.off_here.contains(&kept.plugin))
    }

    /// Whether any plugin marked any row: a list nobody marks pays one test.
    pub fn marks_rows(&self) -> bool {
        self.row_count > 0
    }

    pub fn apply(&mut self, output: Output) -> bool {
        match output {
            Output::SetSlot { plugin, slot, tree } => self.set(&plugin, slot, tree),
            Output::ClearSlot {
                plugin,
                slot,
                subject,
            } => self.clear_for(&plugin, slot, subject.as_deref()),
            Output::Decorate {
                plugin,
                message,
                tree,
                hide,
                inline,
            } => self.decorate_with(&plugin, &message, tree, hide, inline),
            Output::MemberBadge {
                plugin,
                member,
                badge,
            } => self.badge(&plugin, &member, badge),
            Output::MarkPlace {
                plugin,
                kind,
                id,
                mark,
            } => self.mark_place(&plugin, kind, &id, mark),
            Output::ClearPlaces { plugin, kind, id } => {
                self.clear_places(&plugin, kind, id.as_deref())
            }
            Output::Pref { plugin, pref } => self
                .index(&plugin)
                .is_some_and(|plugin| self.prefs.set(plugin, pref)),
            Output::MarkRow {
                plugin,
                room,
                person,
                mark,
            } => self.mark_row(&plugin, &room, person.as_deref(), mark),
            Output::ClearRows { plugin, room } => self.clear_rows(&plugin, room.as_deref()),
        }
    }
}
