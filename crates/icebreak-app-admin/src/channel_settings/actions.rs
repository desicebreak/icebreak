//! Opening a channel's settings, and what its overwrites and saves do.

use super::*;

#[doc(hidden)]
pub trait ChannelSettingsActions {
    /// Opens a Discord channel's or category's settings from its menu, at
    /// their first page.
    fn open_channel_settings(&mut self, room: String) -> Vec<Effect>;

    /// What a room is: a text or voice channel, or a category.
    fn channel_kind(&self, room: &str) -> ChannelKind;

    /// A channel's or category's overwrites, as the latest snapshot has
    /// them; none for one it doesn't know.
    fn snapshot_overwrites(&self, room: &str) -> Option<Vec<ChannelOverwrite>>;

    /// Whether two channels' or categories' overwrites match, by their room
    /// ids, as [`Self::synced`] compares them.
    fn same_overwrites(&self, room: &str, other: &str) -> bool;

    /// Takes a channel's settings for Overview, if they're open.
    fn channel_settings_loaded(&mut self, room: &str, result: Result<ChannelSettings, String>);

    /// Takes Discord's answer to Overview's save, if it was the settings
    /// that saved. Whether it was.
    fn channel_settings_saved(&mut self, result: &Result<Option<String>, String>) -> bool;

    fn overwrites_changed(&mut self, room: String, result: Result<(), String>);

    fn overwrite_names(&mut self, room: String, members: Vec<RoleMember>);

    /// Takes members the picker found, if it's still asking for them.
    /// Whether it was.
    fn overwrite_candidates(&mut self, server: &str, query: &str, members: &[RoleMember]) -> bool;

    /// Keeps the open settings to what this account may still change, as
    /// a new snapshot says, and takes overwrites changed elsewhere.
    #[cfg(feature = "discord")]
    fn follow_channel_settings(&mut self) -> Vec<Effect>;
}
impl ChannelSettingsActions for Application {
    fn open_channel_settings(&mut self, room: String) -> Vec<Effect> {
        if !self.menu_choices(&room).contains(&MenuChoice::EditChannel) {
            return vec![];
        }
        let Some(&section) = self.channel_sections(&room).first() else {
            return vec![];
        };
        let Some(server) = discord::parse_room(&room).map(|(guild, _)| discord::server_id(guild))
        else {
            return vec![];
        };
        let kind = self.channel_kind(&room);
        let overview = self
            .channel_sections(&room)
            .contains(&ChannelSection::Overview);
        let original = self.snapshot_overwrites(&room).unwrap_or_default();
        let region_override = kind == ChannelKind::Voice
            && !self
                .state
                .rooms
                .iter()
                .any(|known| known.id == room && known.mark.kind == MarkKind::Stage);
        let mut screen = ChannelSettingsScreen {
            room: room.clone(),
            server,
            kind,
            section,
            overview: None,
            region_override,
            region_picker: false,
            permissions: Overwrites::new(original, self.everyone_of(&room)),
            saving: false,
            error: None,
            nudge: 0,
        };
        let load = overview && kind != ChannelKind::Category;
        if !load {
            let settings = ChannelSettings {
                name: self.channel_title(&room),
                ..Default::default()
            };
            screen.overview = Some((settings.clone(), settings));
        }
        let names = screen.permissions.unnamed();
        self.state.channel_settings = Some(screen);
        let mut effects = vec![];
        if load {
            effects.push(Effect::Backend(Command::Discord(
                DiscordCommand::ChannelSettings {
                    room: room.clone(),
                    voice: region_override,
                },
            )));
        }
        if !names.is_empty() {
            effects.push(Effect::Backend(Command::Discord(
                DiscordCommand::OverwriteNames {
                    room,
                    members: names,
                },
            )));
        }
        effects
    }

    fn channel_kind(&self, room: &str) -> ChannelKind {
        if self.state.is_category(room) {
            return ChannelKind::Category;
        }
        let voice = self
            .state
            .rooms
            .iter()
            .any(|known| known.id == room && known.voice);
        if voice {
            ChannelKind::Voice
        } else {
            ChannelKind::Text
        }
    }

    fn snapshot_overwrites(&self, room: &str) -> Option<Vec<ChannelOverwrite>> {
        #[cfg(feature = "discord")]
        if let Some((server, Some(id), _)) = self.discord_place(room) {
            let overwrites = match server.server.channel(id) {
                Some(channel) => &channel.overwrites,
                None => &server.categories.get(id)?.overwrites,
            };
            return Some(
                overwrites
                    .iter()
                    .map(|overwrite| ChannelOverwrite {
                        id: overwrite.id.clone(),
                        member: overwrite.member,
                        allow: overwrite.allow,
                        deny: overwrite.deny,
                    })
                    .collect(),
            );
        }
        let _ = room;
        None
    }

    fn same_overwrites(&self, room: &str, other: &str) -> bool {
        let sorted = |mut overwrites: Vec<ChannelOverwrite>| {
            overwrites.retain(|known| known.allow != 0 || known.deny != 0);
            overwrites.sort_by(|a, b| a.id.cmp(&b.id));
            overwrites
        };
        let own = self.snapshot_overwrites(room).map(sorted);
        let theirs = self.snapshot_overwrites(other).map(sorted);
        own == theirs
    }

    fn channel_settings_loaded(&mut self, room: &str, result: Result<ChannelSettings, String>) {
        let Some(screen) = self
            .state
            .channel_settings
            .as_mut()
            .filter(|screen| screen.room == room && screen.overview.is_none())
        else {
            return;
        };
        match result {
            Ok(settings) => screen.overview = Some((settings.clone(), settings)),
            Err(error) => screen.error = Some(error),
        }
    }

    fn channel_settings_saved(&mut self, result: &Result<Option<String>, String>) -> bool {
        let Some(screen) = self
            .state
            .channel_settings
            .as_mut()
            .filter(|screen| screen.saving && screen.permissions.pending.is_none())
        else {
            return false;
        };
        screen.saving = false;
        match result {
            Ok(_) => {
                if let Some(saved) = screen.overview_change()
                    && let Some((original, draft)) = &mut screen.overview
                {
                    *draft = saved.clone();
                    *original = saved;
                }
            }
            Err(error) => screen.error = Some(error.clone()),
        }
        true
    }

    fn overwrites_changed(&mut self, room: String, result: Result<(), String>) {
        let Some(screen) = self
            .state
            .channel_settings
            .as_mut()
            .filter(|screen| screen.room == room && screen.saving)
        else {
            return;
        };
        screen.saving = false;
        let change = screen.permissions.pending.take();
        match (result, change) {
            (Ok(()), Some(change)) => screen.permissions.took(change),
            (Ok(()), None) => {}
            (Err(error), _) => {
                screen.error = Some(error);
                // A role or member Add put in isn't there after all.
                let page = &mut screen.permissions;
                if !page.has(&page.selected) {
                    page.selected = page.everyone.clone();
                }
            }
        }
    }

    fn overwrite_names(&mut self, room: String, members: Vec<RoleMember>) {
        if let Some(screen) = self
            .state
            .channel_settings
            .as_mut()
            .filter(|screen| screen.room == room)
        {
            for member in members {
                let page = &mut screen.permissions;
                page.names.retain(|known| known.id != member.id);
                page.names.push(member);
            }
        }
    }

    fn overwrite_candidates(&mut self, server: &str, query: &str, members: &[RoleMember]) -> bool {
        let Some(adding) = self
            .state
            .channel_settings
            .as_mut()
            .filter(|screen| screen.server == server)
            .and_then(|screen| screen.permissions.adding.as_mut())
            .filter(|adding| adding.query == query)
        else {
            return false;
        };
        adding.found = members.to_vec();
        true
    }

    #[cfg(feature = "discord")]
    fn follow_channel_settings(&mut self) -> Vec<Effect> {
        // While Discord is away nothing may change, but the draft waits
        // for it rather than closing with the settings.
        if !self.state.discord_online {
            return vec![];
        }
        let Some(room) = self
            .state
            .channel_settings
            .as_ref()
            .map(|screen| screen.room.clone())
        else {
            return vec![];
        };
        let sections = self.channel_sections(&room);
        let overwrites = self.snapshot_overwrites(&room);
        let Some(screen) = self.state.channel_settings.as_mut() else {
            return vec![];
        };
        let (Some(overwrites), true) = (overwrites, sections.contains(&screen.section)) else {
            self.state.channel_settings = None;
            return vec![];
        };
        screen.permissions.follow(overwrites);
        let members = screen.permissions.unnamed();
        if members.is_empty() {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::OverwriteNames { room, members },
        ))]
    }
}
