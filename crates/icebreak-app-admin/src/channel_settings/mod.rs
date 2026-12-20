//! A Discord channel's or category's settings, as Discord's client shows
//! them over the window: Overview, its name and, for a text channel, its
//! topic, slowmode and age restriction; and Permissions, its overwrites,
//! which allow or deny each permission to a role or member there. Each page
//! edits a draft against what Discord has, with Discord's unsaved changes
//! bar, as server settings do. See "Channel settings" in docs/discord/server-settings.md.

use crate::prelude::*;
use crate::*;
#[cfg(feature = "discord")]
use icebreak_app_state::state::channel_settings::MANAGE_ROLES;
use icebreak_app_state::state::channel_settings::overwrites::{
    OverwriteConfirm, OverwriteRules, Overwrites,
};
use icebreak_app_state::state::channel_settings::{
    CONNECT, ChannelInput, ChannelSection, ChannelSettingsScreen, VIEW_CHANNEL,
};
use icebreak_model::chat::{ChannelKind, ChannelSettings, MarkKind, Permission};
use icebreak_protocol::chat::{ChannelOverwrite, OverwriteChange, RoleMember};
pub use permissions::{channel_groups, channel_permission};

mod actions;
mod input;

pub use actions::ChannelSettingsActions;
pub use input::ChannelSettingsInputActions;
/// What the window asks of this area.
pub trait ChannelSettingsQueries {
    /// The pages of a channel's settings this account may open.
    fn channel_sections(&self, room: &str) -> Vec<ChannelSection>;
    /// A channel's or category's name, as the sidebar lists it.
    fn channel_title(&self, room: &str) -> String;
    /// What this account may change in a channel's overwrites, as Discord's
    /// client works it out.
    fn overwrite_rules(&self, room: &str) -> OverwriteRules;
    /// The name an overwrite goes by: its role's, or its member's.
    fn overwrite_name(&self, room: &str, overwrite: &ChannelOverwrite) -> String;
    /// The channel's overwrites as Channel Permissions lists them:
    /// @everyone's first, then roles' highest first, then members' by name.
    fn listed_overwrites(&self) -> Vec<ChannelOverwrite>;
    /// The category a channel is in, if this account may change the
    /// category's permissions too, as Discord's sync notice needs: its room
    /// id and name.
    fn sync_category(&self, room: &str) -> Option<(String, String)>;
    /// Whether a channel's overwrites match its category's, as Discord
    /// calls a channel synced; one that changes nothing, as Sync Now gives
    /// @everyone, doesn't count.
    fn synced(&self, room: &str) -> bool;
    /// Whether channel settings show Delete Channel: as the channel's menu
    /// offers it.
    fn may_delete_channel(&self, room: &str) -> bool;
}

trait ChannelSettingsHelpers {
    /// The Discord id of @everyone in the server a room is in: the server's.
    fn everyone_of(&self, room: &str) -> String;
    /// Whether this account could still do what `bit` allows in a channel
    /// with `overwrites`; Discord's client refuses a change after which it
    /// couldn't.
    fn keeps(&self, room: &str, overwrites: &[ChannelOverwrite], bit: u32) -> bool;
    fn delete_from_channel_settings(&mut self, room: String) -> Vec<Effect>;
    /// Saves the open page's draft: Overview's fields, or the overwrites
    /// changed, one at a time.
    fn save_channel_settings(&mut self) -> Vec<Effect>;
}

mod overwrites;
mod permissions;

impl ChannelSettingsQueries for Application {
    fn channel_sections(&self, room: &str) -> Vec<ChannelSection> {
        let mut sections = vec![];
        if !self.state.discord().online {
            return sections;
        }
        if self.may(room, Permission::ManageChannels) {
            sections.push(ChannelSection::Overview);
        }
        if self.may(room, Permission::ManageRoles) {
            sections.push(ChannelSection::Permissions);
        }
        sections
    }

    fn channel_title(&self, room: &str) -> String {
        if let Some(listed) = self.state.rooms.iter().find(|known| known.id == room) {
            return listed.name.clone();
        }
        ids::server_of(room)
            .and_then(|server| {
                self.categories(server)
                    .into_iter()
                    .find(|known| known.id == room)
            })
            .map(|category| category.name)
            .unwrap_or_default()
    }

    fn overwrite_rules(&self, room: &str) -> OverwriteRules {
        #[cfg(feature = "discord")]
        if let Some((server, Some(_), me)) = self.discord_place(room) {
            use icebreak_discord_proto::ready::permission;
            let roles = &server.marks.roles;
            let held = server.server_permissions(me, roles);
            // Manage Permissions as the channel's own overwrites give it,
            // without the server's.
            let overwrites = self.snapshot_overwrites(room).unwrap_or_default();
            let mut given = 0u64;
            let mut apply = |overwrite: &ChannelOverwrite| {
                given = (given & !overwrite.deny) | overwrite.allow;
            };
            if let Some(everyone) = overwrites
                .iter()
                .find(|known| !known.member && known.id == server.id)
            {
                apply(everyone);
            }
            let (allow, deny) = overwrites
                .iter()
                .filter(|known| !known.member && roles.contains(&known.id))
                .fold((0, 0), |(allow, deny), known| {
                    (allow | known.allow, deny | known.deny)
                });
            apply(&ChannelOverwrite {
                allow,
                deny,
                ..Default::default()
            });
            if let Some(mine) = overwrites
                .iter()
                .find(|known| known.member && known.id == me)
            {
                apply(mine);
            }
            return OverwriteRules {
                me: me.to_owned(),
                all: held == permission::ALL,
                granted: given & (1 << MANAGE_ROLES) != 0,
                held,
            };
        }
        let _ = room;
        OverwriteRules::default()
    }

    fn overwrite_name(&self, room: &str, overwrite: &ChannelOverwrite) -> String {
        let Some(screen) = self.state.channel_settings.as_ref() else {
            return overwrite.id.clone();
        };
        if overwrite.member {
            return screen
                .permissions
                .names
                .iter()
                .find(|known| known.id == overwrite.id)
                .map_or_else(|| overwrite.id.clone(), |known| known.name.clone());
        }
        if overwrite.id == screen.permissions.everyone {
            return "@everyone".into();
        }
        self.server_roles(room)
            .into_iter()
            .find(|role| role.id == overwrite.id)
            .map_or_else(|| overwrite.id.clone(), |role| role.name)
    }

    fn listed_overwrites(&self) -> Vec<ChannelOverwrite> {
        let Some(screen) = self.state.channel_settings.as_ref() else {
            return vec![];
        };
        let page = &screen.permissions;
        let roles = self.server_roles(&screen.room);
        let mut listed = page.draft();
        if !listed.iter().any(|known| page.is_everyone(known)) {
            listed.push(ChannelOverwrite {
                id: page.everyone.clone(),
                ..Default::default()
            });
        }
        let rank = |overwrite: &ChannelOverwrite| -> (u8, i64, String) {
            if page.is_everyone(overwrite) {
                return (0, 0, String::new());
            }
            if overwrite.member {
                let name = page
                    .names
                    .iter()
                    .find(|known| known.id == overwrite.id)
                    .map_or_else(|| overwrite.id.clone(), |known| known.name.to_lowercase());
                return (2, 0, name);
            }
            let position = roles
                .iter()
                .find(|role| role.id == overwrite.id)
                .map_or(0, |role| role.position);
            (1, -position, overwrite.id.clone())
        };
        listed.sort_by_key(rank);
        listed
    }

    fn sync_category(&self, room: &str) -> Option<(String, String)> {
        let category = self.category_of(room)?;
        if !self.may(&category, Permission::ManageRoles) {
            return None;
        }
        let name = self.channel_title(&category);
        Some((category, name))
    }

    fn synced(&self, room: &str) -> bool {
        self.category_of(room)
            .is_none_or(|category| self.same_overwrites(room, &category))
    }

    fn may_delete_channel(&self, room: &str) -> bool {
        self.menu_choices(room).contains(&MenuChoice::DeleteChannel)
    }
}

impl ChannelSettingsHelpers for Application {
    fn everyone_of(&self, room: &str) -> String {
        ids::split_room(room)
            .map(|(guild, _)| guild.to_owned())
            .unwrap_or_default()
    }

    fn keeps(&self, room: &str, overwrites: &[ChannelOverwrite], bit: u32) -> bool {
        #[cfg(feature = "discord")]
        if let Some((server, Some(_), me)) = self.discord_place(room) {
            let overwrites: Vec<_> = overwrites
                .iter()
                .map(|overwrite| icebreak_discord_proto::ready::Overwrite {
                    id: overwrite.id.clone(),
                    member: overwrite.member,
                    allow: overwrite.allow,
                    deny: overwrite.deny,
                })
                .collect();
            return server.overwritten(&overwrites, me, &server.marks.roles) & (1 << bit) != 0;
        }
        let _ = (room, overwrites, bit);
        true
    }

    fn delete_from_channel_settings(&mut self, room: String) -> Vec<Effect> {
        let may = self.may_delete_channel(&room);
        let Some(screen) = self.state.channel_settings.as_mut() else {
            return vec![];
        };
        if screen.changed() || screen.saving {
            screen.nudge = screen.nudge.wrapping_add(1);
            return vec![];
        }
        if !may {
            return vec![];
        }
        self.state.channel_settings = None;
        self.dispatch(Action::Place(PlaceAction::AskChannel(ChannelAsk::Delete(
            room,
        ))))
    }

    fn save_channel_settings(&mut self) -> Vec<Effect> {
        let Some(room) = self
            .state
            .channel_settings
            .as_ref()
            .map(|screen| &screen.room)
        else {
            return vec![];
        };
        let me = self.overwrite_rules(room).me;
        let online = self.state.discord().online;
        let Some(screen) = self.state.channel_settings.as_mut() else {
            return vec![];
        };
        if !screen.ready() || !online {
            return vec![];
        }
        let room = screen.room.clone();
        if let Some(settings) = screen.overview_change() {
            let change_region = screen.region_override
                && screen
                    .overview
                    .as_ref()
                    .is_some_and(|(original, _)| original.rtc_region != settings.rtc_region);
            screen.region_picker = false;
            screen.saving = true;
            screen.error = None;
            return vec![Effect::Backend(Command::Server(
                ServerCommand::EditChannel {
                    room,
                    kind: screen.kind,
                    change_region,
                    settings: Box::new(settings),
                },
            ))];
        }
        if screen.permissions.changed() {
            let change = OverwriteChange::Put(screen.permissions.to_save(&me));
            screen.permissions.pending = Some(change.clone());
            screen.saving = true;
            screen.error = None;
            return vec![Effect::Backend(Command::Server(
                ServerCommand::ChangeOverwrites { room, change },
            ))];
        }
        vec![]
    }
}
