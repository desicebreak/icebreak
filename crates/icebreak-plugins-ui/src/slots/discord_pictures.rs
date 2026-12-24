use super::*;

impl Slots {
    /// Every picture on Discord's own CDN that plugins draw (an avatar or an
    /// icon in a cell, in a place's mark, on a tab, on a reaction chip): the
    /// window fetches them through the core's picture store, and the store
    /// keeps them while a drawing names them, as it keeps the avatars on screen.
    pub fn discord_pictures(&self) -> Vec<String> {
        let drawn = self.drawn.iter().map(|drawn| drawn.tree.as_ref());
        let decorated = self
            .decorations
            .iter()
            .filter_map(|decoration| decoration.tree.as_deref());
        drawn
            .chain(decorated)
            .flat_map(|tree| {
                tree.cells()
                    .into_iter()
                    .flat_map(super::super::ui::Cell::pictures)
            })
            .chain(self.surface_pictures().map(|(_, src)| src))
            .chain(self.place_pictures())
            // A badge's pictures (Discord's profile badges beside a name): left
            // out, nothing asked the store for them and they never came, or
            // they came for a profile card and went when it closed.
            .chain(self.badge_pictures().map(|(_, src)| src))
            .filter_map(|src| match super::super::ui::source(src) {
                Some(source @ super::super::ui::Source::Web { url, .. })
                    if source.discord_cdn() =>
                {
                    Some(url.to_owned())
                }
                _ => None,
            })
            .chain(self.reaction_pictures())
            .collect()
    }

    /// The pictures plugins put on messages' reaction chips, for the window to
    /// fetch with the avatars on screen.
    pub fn reaction_pictures(&self) -> impl Iterator<Item = String> + '_ {
        self.decorations
            .iter()
            .flat_map(|kept| kept.inline.reactions.iter())
            .flat_map(icebreak_plugin_api::message::ReactionChip::addresses)
    }

    /// What plugins draw under a message, in the order of the plugins (their
    /// place in the names), not of their last answers: a plugin answering
    /// again moves its decoration to the back of the kept list, and the row
    /// must not draw its plugins' badges in a new order each time one does.
    pub fn decorations<'a>(&'a self, message: &'a str) -> impl Iterator<Item = &'a Decoration> {
        let mut theirs: Vec<&Decoration> = self
            .decorations
            .iter()
            .filter(move |kept| kept.message == message && !self.off_here.contains(&kept.plugin))
            .collect();
        theirs.sort_by_key(|kept| kept.plugin);
        theirs.into_iter()
    }

    /// What is hidden for one message, across every plugin that asked: a row
    /// any of them hides is hidden, and so is one's media. The timeline asks
    /// this for each message it shows, so it is one lookup in the map kept
    /// beside the decorations, and a row nobody filtered costs that and
    /// nothing else.
    pub fn hidden(&self, message: &str) -> Hidden {
        self.hidden.get(message).copied().unwrap_or_default()
    }

    /// The words on the cover a plugin puts over a message's pictures, when
    /// it gave some.
    pub fn cover_words(&self, message: &str) -> Option<&str> {
        self.decorations
            .iter()
            .filter(|kept| kept.message == message && kept.blur_media)
            .map(|kept| kept.inline.cover.as_str())
            .find(|words| !words.is_empty())
    }

    /// The person showed a message a plugin hid behind a placeholder
    /// (Show Message): it draws as a message again.
    pub fn reveal(&mut self, message: &str) {
        if self.revealed.len() >= 512 {
            self.revealed.clear();
        }
        self.revealed.insert(message.to_owned());
        self.note_hidden(message);
    }

    /// Whether any plugin hides a row: while none does, the timeline builds
    /// its rows as they are and copies nothing.
    pub fn hides_rows(&self) -> bool {
        self.hidden.values().any(|hidden| hidden.row)
    }

    /// Whether what plugins hide changed since the timeline built its rows,
    /// which is what builds them again; see [`Slots::take_hidden_changed`].
    pub fn hidden_changed(&self) -> bool {
        self.hidden_changed
    }

    /// Whether what plugins hide changed since this was last called, which is
    /// what builds the timeline's rows again: a row that's hidden goes, and one
    /// whose pictures were hidden keeps them until it's built again.
    pub fn take_hidden_changed(&mut self) -> bool {
        std::mem::take(&mut self.hidden_changed)
    }

    /// Sums what the decorations kept for one message hide, after one of them
    /// changed or went. The map the timeline asks of is kept in step here and
    /// not rebuilt per row, and a call that leaves it as it was costs one
    /// comparison and says nothing changed.
    pub(super) fn note_hidden(&mut self, message: &str) {
        let mut hidden = Hidden::default();
        let (mut hiding, mut collapsing) = (0, 0);
        for kept in self
            .decorations
            .iter()
            .filter(|kept| kept.message == message)
        {
            hidden.row |= kept.hide;
            hidden.media |= kept.hide_media;
            hidden.blur |= kept.blur_media;
            hidden.embeds |= kept.hide_embeds;
            if kept.hide {
                hiding += 1;
                collapsing += usize::from(kept.collapse);
            }
        }
        // A placeholder only when every plugin that hides the row asked for
        // one; a row the person showed is the row again.
        hidden.collapse = hidden.row && hiding == collapsing;
        if hidden.collapse && self.revealed.contains(message) {
            hidden.row = false;
            hidden.collapse = false;
        }
        let was = self.hidden.get(message).copied().unwrap_or_default();
        if hidden == was {
            return;
        }
        if hidden.none() {
            self.hidden.remove(message);
        } else {
            match self.hidden.get_mut(message) {
                Some(kept) => *kept = hidden,
                // The id is written down once, when an answer first hides
                // something, and read for each row the timeline shows.
                None => {
                    self.hidden.insert(message.to_owned(), hidden);
                }
            }
        }
        self.hidden_changed = true;
    }

    /// The messages whose decorations changed since this was last called.
    pub fn take_decorated(&mut self) -> Vec<String> {
        std::mem::take(&mut self.decorated)
    }

    /// Sets, changes or takes away a plugin's badge for one person; false when
    /// nothing changed. A person keeps at most [`BADGES_PER_MEMBER`] badges, and
    /// an answer beyond that is dropped.
    ///
    /// An answer of none is kept too: the person was asked, so scrolling back
    /// to them asks nothing again.
    pub fn badge(&mut self, plugin: &str, member: &str, badge: Option<Badge>) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let place = self
            .badges
            .iter()
            .position(|kept| kept.plugin == plugin && kept.member == member);
        let old = place.and_then(|place| self.badges.remove(place));
        if badge.is_some()
            && old.as_ref().is_none_or(|old| old.badge.is_none())
            && self
                .badges
                .iter()
                .filter(|kept| kept.member == member && kept.badge.is_some())
                .count()
                >= BADGES_PER_MEMBER
        {
            // The row keeps the badges it had: a person's name has room for a
            // few, and the plugin's answer is the one that came last.
            if let Some(old) = old {
                self.badges.push_back(old);
            }
            return false;
        }
        let changed = old.as_ref().and_then(|old| old.badge.as_ref()) != badge.as_ref();
        self.badges.push_back(Badged {
            member: member.to_owned(),
            plugin,
            badge,
            stale: false,
        });
        while self.badges.len() > BADGES {
            if let Some(gone) = self.badges.pop_front() {
                self.badged.push(gone.member);
            }
        }
        if !changed {
            return false;
        }
        self.badged.push(member.to_owned());
        self.changes[Slot::ProfileBadges as usize] += 1;
        true
    }

    /// What plugins badge a person with, in the order of the plugins (as
    /// [`Self::decorations`]: an answer again doesn't reorder the row), each
    /// with its plugin's name for the row's screen reader.
    pub fn badges<'a>(
        &'a self,
        member: &'a str,
    ) -> impl Iterator<Item = (&'a PluginName, &'a Badge)> {
        let mut theirs: Vec<&Badged> = self
            .badges
            .iter()
            .filter(move |kept| kept.member == member && !self.off_here.contains(&kept.plugin))
            .collect();
        theirs.sort_by_key(|kept| kept.plugin);
        theirs
            .into_iter()
            .filter_map(|kept| Some((self.names.get(kept.plugin)?, kept.badge.as_ref()?)))
    }

    /// How many plugins have answered for a person, badged or not: a member the
    /// member list shows asks each of the rest again.
    pub fn members_asked(&self, member: &str) -> usize {
        self.badges
            .iter()
            .filter(|kept| kept.member == member && !kept.stale)
            .count()
    }

    /// Marks what one plugin said about every person as to be asked again
    /// (`ui.redecorate_members`), keeping it drawn until the new answer
    /// replaces it; false when it had said nothing.
    pub fn rebadge(&mut self, plugin: &str) -> bool {
        let Some(plugin) = self.index(plugin) else {
            return false;
        };
        let mut any = false;
        for kept in self.badges.iter_mut().filter(|kept| kept.plugin == plugin) {
            kept.stale = true;
            any = true;
        }
        any
    }

    /// The people whose badges changed since this was last called.
    pub fn take_badged(&mut self) -> Vec<String> {
        std::mem::take(&mut self.badged)
    }

    /// Marks every badge as to be asked again, keeping each drawn until its
    /// plugin answers again: what a new snapshot of the same member list does
    /// (someone's roles or name may have changed). Forgetting them there drew
    /// every row of the list without its badges for the frames the plugins
    /// took to answer. False when none is kept.
    pub fn members_refreshed(&mut self) -> bool {
        for kept in &mut self.badges {
            kept.stale = true;
        }
        !self.badges.is_empty()
    }

    /// Forgets every badge, which is what another room's member list does:
    /// other people, or the same people in another server, so what a plugin
    /// said about them may not hold there.
    pub fn members_changed(&mut self) -> bool {
        if self.badges.is_empty() {
            return false;
        }
        self.badges.clear();
        true
    }

    /// What plugins put on a place, in the order they first marked it, each
    /// with its plugin's name; a plugin turned off here marks nothing.
    pub fn place_marks<'a>(
        &'a self,
        kind: crate::places::PlaceKind,
        id: &str,
    ) -> impl Iterator<Item = (&'a PluginName, &'a crate::places::PlaceMark)> {
        self.places
            .marks(kind, id)
            .filter(|(plugin, _)| !self.off_here.contains(plugin))
            .filter_map(|(plugin, mark)| Some((self.names.get(plugin)?, mark)))
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// Whether any plugin marked a place of this list: a list nobody marks
    /// pays one test.
    pub fn marks_places(&self, kind: crate::places::PlaceKind) -> bool {
        self.places.any(kind)
    }

    /// The pictures plugins put on places, for the window to fetch.
    pub fn place_pictures(&self) -> impl Iterator<Item = &str> {
        self.places.pictures()
    }

    /// The pictures from the web a plugin's tab strip and column show, with
    /// the plugin's name, for the window to fetch as it fetches a cell's.
    pub fn surface_pictures(&self) -> impl Iterator<Item = (&PluginName, &str)> {
        let tabs = self.tabs().into_iter().flat_map(|(plugin, strip)| {
            strip
                .tabs
                .iter()
                .chain(strip.bookmarks.iter())
                .filter_map(move |tab| Some((plugin, tab.icon.as_deref()?)))
        });
        let column = self.column().into_iter().flat_map(|(plugin, column)| {
            column
                .entries
                .iter()
                .filter_map(move |entry| Some((plugin, entry.icon.as_deref()?)))
        });
        tabs.chain(column)
            .filter(|(_, icon)| icon.starts_with("https://"))
    }

    /// The pictures plugins' badges carry, with the plugin's name, for the
    /// window to fetch as it fetches a cell's: the author line's, the member
    /// list's and the rows'.
    pub fn badge_pictures(&self) -> impl Iterator<Item = (&PluginName, &str)> {
        let author = self.decorations.iter().flat_map(move |kept| {
            kept.inline
                .author
                .iter()
                .flat_map(|badge| badge.images.iter())
                .filter_map(move |picture| {
                    Some((self.names.get(kept.plugin)?, picture.src.as_str()))
                })
        });
        let member = self.badges.iter().flat_map(move |kept| {
            kept.badge
                .iter()
                .flat_map(Badge::all)
                .flat_map(|badge| badge.images.iter())
                .filter_map(move |picture| {
                    Some((self.names.get(kept.plugin)?, picture.src.as_str()))
                })
        });
        let rows = self.rows.values().flatten().flat_map(move |kept| {
            kept.mark
                .badges
                .iter()
                .flat_map(Badge::all)
                .flat_map(|badge| badge.images.iter())
                .filter_map(move |picture| {
                    Some((self.names.get(kept.plugin)?, picture.src.as_str()))
                })
        });
        author.chain(member).chain(rows)
    }

    /// How many times the places' marks changed.
    pub fn place_changes(&self) -> u64 {
        self.places.changes()
    }

    /// The picker's options plugins asked for, the first to ask winning.
    pub fn picker_options(&self) -> crate::prefs::PickerOptions {
        self.prefs.picker(&self.off_here)
    }

    /// The picture viewer's and the players' options plugins asked for.
    pub fn media_options(&self) -> crate::prefs::MediaOptions {
        self.prefs.media(&self.off_here)
    }

    /// How links open, as plugins asked (`ui.link_options`).
    pub fn link_options(&self) -> crate::prefs::LinkOptions {
        self.prefs.links(&self.off_here)
    }

    /// What running plugins say of streamer mode (`privacy.request`), by
    /// their names.
    pub fn privacy_asks(&self) -> crate::prefs::PrivacyAsks {
        let mut asks = crate::prefs::PrivacyAsks::default();
        for (plugin, ask) in self.prefs.privacy(&self.off_here) {
            let name = self
                .names
                .get(plugin)
                .map_or_else(String::new, |name| name.name.clone());
            let said = (name, ask.reason);
            if ask.on {
                asks.on.push(said);
            } else {
                asks.off.push(said);
            }
        }
        asks
    }

    /// How the account goes idle, as a plugin asked (`presence.idle_options`).
    pub fn idle_options(&self) -> Option<crate::prefs::IdleOptions> {
        self.prefs.idle(&self.off_here)
    }

    /// The parts of the window plugins hide while they run
    /// (`ui.hide_parts`), each with its plugin's id.
    pub fn hidden_parts(&self) -> Vec<(crate::ui::Part, String)> {
        self.prefs
            .hidden_parts(&self.off_here)
            .into_iter()
            .filter_map(|(part, plugin)| self.names.get(plugin).map(|name| (part, name.id.clone())))
            .collect()
    }

    /// The tab strip over the conversation, with the id of the plugin whose
    /// it is; none when no plugin set one (or the one that did is off here).
    pub fn tabs(&self) -> Option<(&PluginName, &crate::prefs::TabStrip)> {
        let (plugin, tabs) = self.prefs.tabs(&self.off_here)?;
        Some((self.names.get(plugin)?, tabs))
    }

    /// How a pane folds (`ui.fold_panes`), the first plugin to fold it
    /// winning.
    pub fn fold(&self, pane: crate::prefs::FoldPane) -> Option<(&PluginName, &crate::prefs::Fold)> {
        let (plugin, fold) = self.prefs.fold(pane, &self.off_here)?;
        Some((self.names.get(plugin)?, fold))
    }

    /// Whether a plugin puts a dot by the room in split view
    /// (`ui.mark_beside`).
    pub fn beside_dot(&self) -> bool {
        self.prefs.beside_dot(&self.off_here)
    }

    /// Where plugins asked typing to go (`ui.focus_beside`), for the window
    /// to take once.
    pub fn take_focus_acts(&mut self) -> Vec<String> {
        self.prefs.take_focus_acts()
    }

    /// The panes plugins asked to pin or unpin (`ui.pin_pane`), for the
    /// window to take once.
    pub fn take_pin_acts(&mut self) -> Vec<(crate::prefs::FoldPane, bool)> {
        self.prefs.take_pin_acts()
    }

    /// The column by the rail, with the plugin whose it is.
    pub fn column(&self) -> Option<(&PluginName, &crate::prefs::SideColumn)> {
        let (plugin, column) = self.prefs.column(&self.off_here)?;
        Some((self.names.get(plugin)?, column))
    }

    /// The colours plugins lay over the theme while they run
    /// (`ui.set_colors`): token, colour and the plugin's id.
    pub fn colours(&self) -> Vec<(&'static str, u32, String)> {
        self.prefs
            .colours(&self.off_here)
            .into_iter()
            .filter_map(|(token, colour, plugin)| {
                self.names
                    .get(plugin)
                    .map(|name| (token, colour, name.id.clone()))
            })
            .collect()
    }

    /// Whose cameras plugins keep from showing in the call
    /// (`voice.hide_video`).
    pub fn hidden_video(&self) -> crate::prefs::HiddenVideo {
        self.prefs.hidden_video(&self.off_here)
    }
}
