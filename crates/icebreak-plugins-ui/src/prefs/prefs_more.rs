use super::*;

impl Prefs {
    /// Takes a plugin's ask in place of its last of that kind; false when
    /// nothing changed.
    pub fn set(&mut self, plugin: usize, pref: Pref) -> bool {
        if let Pref::Reveal { room, message } = pref {
            if self.reveals.len() < 64 {
                self.reveals.push((room, message));
            }
            self.changes += 1;
            return true;
        }
        if let Pref::FolderOpen { folder, open } = pref {
            if self.folder_acts.len() < 64 {
                self.folder_acts.push((folder, open));
            }
            self.changes += 1;
            return true;
        }
        if let Pref::FocusBeside(to) = pref {
            if self.focus_acts.len() < 64 {
                self.focus_acts.push(to);
            }
            self.changes += 1;
            return true;
        }
        if let Pref::PinPane { pane, pinned } = pref {
            if self.pin_acts.len() < 64 {
                self.pin_acts.push((pane, pinned));
            }
            self.changes += 1;
            return true;
        }
        let place = match self.asked.iter().position(|asked| asked.plugin == plugin) {
            Some(place) => place,
            None => {
                self.asked.push(Asked {
                    plugin,
                    ..Asked::default()
                });
                self.asked.len() - 1
            }
        };
        let asked = &mut self.asked[place];
        let changed = match pref {
            Pref::Picker(picker) if asked.picker != picker => {
                asked.picker = picker;
                true
            }
            Pref::Suggestions(suggestions) if asked.suggestions != suggestions => {
                asked.suggestions = suggestions;
                true
            }
            Pref::Media(media) if asked.media != media => {
                asked.media = media;
                true
            }
            Pref::Time(time) if asked.time != time => {
                asked.time = time;
                true
            }
            Pref::HideVideo(hidden) if asked.hidden_video != hidden => {
                asked.hidden_video = hidden;
                true
            }
            Pref::Links(links) if asked.links != links => {
                asked.links = links;
                true
            }
            Pref::Privacy(privacy) if asked.privacy != privacy => {
                asked.privacy = privacy;
                true
            }
            Pref::HiddenParts(parts) if asked.hidden_parts != parts => {
                asked.hidden_parts = parts;
                true
            }
            Pref::Colours(colours) if asked.colours != colours => {
                asked.colours = colours;
                true
            }
            Pref::Idle(idle) if asked.idle != idle => {
                asked.idle = idle;
                true
            }
            Pref::Tabs(tabs) if asked.tabs != tabs => {
                asked.tabs = tabs;
                true
            }
            Pref::Column(column) if asked.column != column => {
                asked.column = column;
                true
            }
            Pref::Folds { sidebar, members }
                if asked.fold_sidebar != sidebar || asked.fold_members != members =>
            {
                asked.fold_sidebar = sidebar;
                asked.fold_members = members;
                true
            }
            Pref::BesideDot(dot) if asked.beside_dot != dot => {
                asked.beside_dot = dot;
                true
            }
            _ => false,
        };
        self.asked.retain(|asked| {
            asked.picker.is_some()
                || !asked.suggestions.is_empty()
                || asked.media.is_some()
                || asked.time.is_some()
                || asked.hidden_video.is_some()
                || asked.links.is_some()
                || asked.privacy.is_some()
                || !asked.hidden_parts.is_empty()
                || !asked.colours.is_empty()
                || asked.idle.is_some()
                || asked.tabs.is_some()
                || asked.column.is_some()
                || asked.fold_sidebar.is_some()
                || asked.fold_members.is_some()
                || asked.beside_dot
        });
        if changed {
            self.changes += 1;
        }
        changed
    }

    /// Takes away everything a plugin asked; false when it asked nothing.
    pub fn forget(&mut self, plugin: usize) -> bool {
        let before = self.asked.len();
        self.asked.retain(|asked| asked.plugin != plugin);
        let changed = self.asked.len() != before;
        if changed {
            self.changes += 1;
        }
        changed
    }

    pub fn clear_all(&mut self) -> bool {
        let changed = !self.asked.is_empty();
        self.asked.clear();
        if changed {
            self.changes += 1;
        }
        changed
    }

    /// The picker's options from every plugin not in `off`, the first to
    /// set each one winning; the servers hidden are all of theirs together.
    pub fn picker(&self, off: &[usize]) -> PickerOptions {
        let mut options = PickerOptions::default();
        for picker in self
            .asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .filter_map(|asked| asked.picker.as_ref())
        {
            options.gif_insert = options.gif_insert.or(picker.gif_insert);
            options.sticker_insert = options.sticker_insert.or(picker.sticker_insert);
            options.hide_unavailable = options.hide_unavailable.or(picker.hide_unavailable);
            options.suggest = options.suggest.or(picker.suggest);
            options.favourites_first = options.favourites_first.or(picker.favourites_first);
            options.gifs_favourites = options.gifs_favourites.or(picker.gifs_favourites);
            options.locked_emoji = options.locked_emoji.or(picker.locked_emoji);
            options.locked_stickers = options.locked_stickers.or(picker.locked_stickers);
            for server in &picker.hide_servers {
                if !options.hide_servers.contains(server) {
                    options.hide_servers.push(server.clone());
                }
            }
        }
        options
    }

    /// The viewer's and the players' options from every plugin not in `off`,
    /// the first to set each one winning.
    pub fn media(&self, off: &[usize]) -> MediaOptions {
        let mut options = MediaOptions::default();
        for media in self
            .asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .filter_map(|asked| asked.media.as_ref())
        {
            options.viewer_zoom = options.viewer_zoom.or(media.viewer_zoom);
            options.zoom_speed = options.zoom_speed.or(media.zoom_speed);
            options.max_zoom = options.max_zoom.or(media.max_zoom);
            options.invert_scroll = options.invert_scroll.or(media.invert_scroll);
            options.video_loop = options.video_loop.or(media.video_loop);
            options.voice_loop = options.voice_loop.or(media.voice_loop);
            options.voice_speed = options.voice_speed.or(media.voice_speed);
        }
        options
    }

    /// Every say in streamer mode from plugins not in `off`, each with its
    /// plugin's place in the names, in the order they asked.
    pub fn privacy(&self, off: &[usize]) -> Vec<(usize, PrivacyAsk)> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .filter_map(|asked| Some((asked.plugin, asked.privacy.clone()?)))
            .collect()
    }

    /// How links open, from every plugin not in `off`, the first to set each
    /// thing winning.
    pub fn links(&self, off: &[usize]) -> LinkOptions {
        let mut options = LinkOptions::default();
        for links in self
            .asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .filter_map(|asked| asked.links.as_ref())
        {
            options.ask_masked = options.ask_masked.or(links.ask_masked);
        }
        options
    }

    /// Whose cameras plugins not in `off` keep from showing: everyone's if
    /// one hides all, else everyone any of them names.
    pub fn hidden_video(&self, off: &[usize]) -> HiddenVideo {
        let mut hidden = HiddenVideo::default();
        for asked in self
            .asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .filter_map(|asked| asked.hidden_video.as_ref())
        {
            hidden.all |= asked.all;
            for person in &asked.people {
                if !hidden.people.contains(person) {
                    hidden.people.push(person.clone());
                }
            }
        }
        hidden
    }

    /// The time patterns of the first plugin not in `off` that gave some.
    pub fn time(&self, off: &[usize]) -> Option<TimeOptions> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .find_map(|asked| asked.time.clone())
    }

    /// Every plugin's suggestions, with its place in the names.
    pub fn suggestions<'a>(
        &'a self,
        off: &'a [usize],
    ) -> impl Iterator<Item = (usize, &'a Suggestion)> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .flat_map(|asked| {
                asked
                    .suggestions
                    .iter()
                    .map(move |suggestion| (asked.plugin, suggestion))
            })
    }

    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// How the account goes idle, from the first plugin not in `off` that
    /// said.
    pub fn idle(&self, off: &[usize]) -> Option<IdleOptions> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .find_map(|asked| asked.idle)
    }

    /// The parts every plugin not in `off` hides, each with its plugin's
    /// place in the names, so the window can leave out a plugin whose look
    /// the person turned off.
    pub fn hidden_parts(&self, off: &[usize]) -> Vec<(crate::ui::Part, usize)> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .flat_map(|asked| {
                asked
                    .hidden_parts
                    .iter()
                    .map(move |&part| (part, asked.plugin))
            })
            .collect()
    }

    /// The colours the plugins not in `off` lay over the theme, each token
    /// once, the first plugin to set it winning, with that plugin's place in
    /// the names.
    pub fn colours(&self, off: &[usize]) -> Vec<(&'static str, u32, usize)> {
        let mut colours: Vec<(&'static str, u32, usize)> = Vec::new();
        for asked in self
            .asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
        {
            for &(token, colour) in &asked.colours {
                if !colours.iter().any(|(set, _, _)| *set == token) {
                    colours.push((token, colour, asked.plugin));
                }
            }
        }
        colours
    }

    /// The tab strip the window shows: the first plugin not in `off` that
    /// set one, with its place in the names.
    pub fn tabs(&self, off: &[usize]) -> Option<(usize, &TabStrip)> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .find_map(|asked| asked.tabs.as_ref().map(|tabs| (asked.plugin, tabs)))
    }

    /// The column the window shows by the rail: the first plugin not in
    /// `off` that set one, with its place in the names.
    pub fn column(&self, off: &[usize]) -> Option<(usize, &SideColumn)> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .find_map(|asked| asked.column.as_ref().map(|column| (asked.plugin, column)))
    }

    /// How a pane folds: the first plugin not in `off` that folds it, with
    /// its place in the names.
    pub fn fold(&self, pane: FoldPane, off: &[usize]) -> Option<(usize, &Fold)> {
        self.asked
            .iter()
            .filter(|asked| !off.contains(&asked.plugin))
            .find_map(|asked| {
                match pane {
                    FoldPane::Sidebar => asked.fold_sidebar.as_ref(),
                    FoldPane::Members => asked.fold_members.as_ref(),
                }
                .map(|fold| (asked.plugin, fold))
            })
    }

    /// Whether a plugin not in `off` puts a dot by the room in split view.
    pub fn beside_dot(&self, off: &[usize]) -> bool {
        self.asked
            .iter()
            .any(|asked| asked.beside_dot && !off.contains(&asked.plugin))
    }

    /// Where plugins asked typing to go since the window last took it
    /// (`ui.focus_beside`), in order.
    pub fn take_focus_acts(&mut self) -> Vec<String> {
        std::mem::take(&mut self.focus_acts)
    }

    /// The panes plugins asked to pin or unpin since the window last took
    /// them (`ui.pin_pane`), in order.
    pub fn take_pin_acts(&mut self) -> Vec<(FoldPane, bool)> {
        std::mem::take(&mut self.pin_acts)
    }

    /// The folders plugins asked to open or close since the window last took
    /// them (`ui.open_folder`), in order.
    pub fn take_folder_acts(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.folder_acts)
    }

    /// The spoilers plugins asked to show since the window last took them.
    pub fn take_reveals(&mut self) -> Vec<(String, Option<String>)> {
        std::mem::take(&mut self.reveals)
    }
}
