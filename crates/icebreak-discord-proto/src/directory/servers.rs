//! What a server's roles and settings let this account do, how it notifies
//! this account, and its categories, read from the snapshot's servers.

use std::sync::Arc;

use icebreak_model::{
    chat::{
        ListedCategory, Notifications, NotifyLevel, Permission, RoleRules, RoleTable, ServerInfo,
        ServerNotifications, ServerRole,
    },
    directory::Servers,
};

use crate::ids::room_id;
use crate::{
    notifications::Level,
    ready::{allowed::bits, permission},
    snapshot::Snapshot,
};

fn level(level: Level) -> NotifyLevel {
    match level {
        Level::All => NotifyLevel::All,
        Level::Mentions => NotifyLevel::Mentions,
        Level::Nothing => NotifyLevel::Nothing,
    }
}

impl Servers for Snapshot {
    fn knows(&self, place: &str) -> bool {
        self.place(place).is_some()
    }

    fn server_info(&self, place: &str) -> Option<ServerInfo> {
        let (server, _, _) = self.place(place)?;
        Some(ServerInfo {
            name: server.name.clone(),
            owner: server.owner_id.clone(),
            mfa_required: server.mfa_level != 0,
            verified: server.verified,
            premium_tier: server.premium_tier,
            community: server.community,
        })
    }

    fn my_roles(&self, place: &str) -> Option<Arc<[String]>> {
        let (server, _, _) = self.place(place)?;
        Some(server.marks.roles.as_slice().into())
    }

    fn role_rules(&self, place: &str) -> Option<RoleRules> {
        let (known, _, me) = self.place(place)?;
        let roles = &known.marks.roles;
        let without = roles
            .iter()
            .map(|role| {
                let rest: Vec<String> =
                    roles.iter().filter(|held| *held != role).cloned().collect();
                (role.clone(), known.server_permissions(me, &rest))
            })
            .collect();
        Some(RoleRules {
            owner: known.owner_id.as_deref() == Some(me),
            top: known.top_position(roles),
            roles: roles.clone(),
            held: known.server_permissions(me, roles),
            without,
        })
    }

    fn role_table(&self, place: &str) -> Option<RoleTable> {
        let (server, _, _) = self.place(place)?;
        Some(RoleTable {
            owner: server.owner_id.clone(),
            names: Arc::clone(&server.role_names),
            bits: Arc::clone(&server.roles),
            everyone: server.id.clone(),
        })
    }

    fn member_may(
        &self,
        place: &str,
        user: &str,
        roles: &[String],
        permission: Permission,
    ) -> bool {
        let Some((server, channel, _)) = self.place(place) else {
            return false;
        };
        let held = match channel {
            None => server.server_permissions(user, roles),
            Some(channel) => match server.server.channel(channel) {
                Some(channel) => server.channel_permissions(channel, user, roles),
                None => return false,
            },
        };
        held & bits(permission) != 0
    }

    fn server_roles(&self, place: &str) -> Vec<ServerRole> {
        let Some((server, _, _)) = self.place(place) else {
            return vec![];
        };
        let mut roles: Vec<ServerRole> = server
            .role_names
            .iter()
            .filter(|(id, _)| **id != server.id)
            .map(|(id, name)| ServerRole {
                id: id.clone(),
                name: name.clone(),
                position: server.role_positions.get(id).copied().unwrap_or_default(),
                color: server.role_colors.get(id).map(|(_, color)| *color),
                managed: server.managed_roles.contains(id),
            })
            .collect();
        roles.sort_by(|a, b| b.position.cmp(&a.position).then_with(|| a.id.cmp(&b.id)));
        roles
    }

    fn roles_known(&self, room: &str) -> Option<bool> {
        let (server, Some(_), _) = self.place(room)? else {
            return None;
        };
        Some(!server.roles.is_empty())
    }

    fn outranks(&self, place: &str, user: &str, roles: &[String]) -> bool {
        self.place(place)
            .is_some_and(|(server, _, me)| server.outranks(me, &server.marks.roles, user, roles))
    }

    fn may_grant(&self, place: &str, role: &str) -> bool {
        self.place(place)
            .is_some_and(|(server, _, me)| server.may_grant(me, &server.marks.roles, role))
    }

    fn notifications(&self, place: &str) -> Option<Notifications> {
        let (server, channel, _) = self.place(place)?;
        let settings = &server.marks.notifications;
        let now = crate::snapshot::now_ms();
        let server_level = settings.level.unwrap_or(server.default_level);
        let Some(channel) = channel else {
            return Some(Notifications {
                muted: settings.mute.active(now),
                muted_until: settings.mute.until.filter(|_| settings.mute.active(now)),
                level: settings.level.map(level),
                inherited: level(server.default_level),
            });
        };
        if let Some(known) = server.server.channel(channel)
            && let Some(thread) = known.thread.as_ref()
        {
            let inherited = server.parent(known).map_or(server_level, |parent| {
                settings
                    .of(&parent.id)
                    .level
                    .or_else(|| {
                        parent
                            .parent
                            .as_deref()
                            .and_then(|category| settings.of(category).level)
                    })
                    .unwrap_or(server_level)
            });
            let muted = thread.mute.active(now);
            return Some(Notifications {
                muted,
                muted_until: thread.mute.until.filter(|_| muted),
                level: thread.level.map(level),
                inherited: level(inherited),
            });
        }
        let own = settings.of(channel);
        let category = server
            .text_channels
            .iter()
            .chain(&server.voice_channels)
            .find(|known| known.id == channel)
            .and_then(|known| known.parent.as_deref());
        let inherited = category
            .and_then(|category| settings.of(category).level)
            .unwrap_or(server_level);
        Some(Notifications {
            muted: own.mute.active(now),
            muted_until: own.mute.until.filter(|_| own.mute.active(now)),
            level: own.level.map(level),
            inherited: level(inherited),
        })
    }

    fn server_notifications(&self, server: &str) -> Option<ServerNotifications> {
        let own = self.notifications(server)?;
        let (known, None, _) = self.place(server)? else {
            return None;
        };
        let settings = &known.marks.notifications;
        Some(ServerNotifications {
            own,
            suppress_everyone: settings.suppress_everyone,
            suppress_roles: settings.suppress_roles,
            hide_muted: settings.hide_muted_channels,
            show_all: known.community.then_some(!settings.follows_only()),
        })
    }

    fn category_of(&self, room: &str) -> Option<String> {
        let (server, Some(channel), _) = self.place(room)? else {
            return None;
        };
        server
            .text_channels
            .iter()
            .chain(&server.voice_channels)
            .find(|known| known.id == channel)
            .and_then(|known| known.parent.as_deref())
            .filter(|parent| server.categories.contains_key(*parent))
            .map(|parent| room_id(&server.id, parent))
    }

    fn categories(&self, server: &str) -> Vec<ListedCategory> {
        let Some((known, None, me)) = self.place(server) else {
            return vec![];
        };
        let roles = &known.marks.roles;
        let mut categories: Vec<_> = known
            .categories
            .iter()
            .filter(|(id, _)| {
                known
                    .category_permissions(id, me, roles)
                    .is_some_and(|held| held & permission::VIEW_CHANNEL != 0)
            })
            .collect();
        categories.sort_by_key(|(id, category)| (category.position, id.as_str()));
        categories
            .into_iter()
            .map(|(id, category)| ListedCategory {
                id: room_id(&known.id, id),
                name: category.name.clone(),
                empty: !known
                    .text_channels
                    .iter()
                    .chain(&known.voice_channels)
                    .any(|channel| channel.parent.as_ref() == Some(id)),
            })
            .collect()
    }

    fn channel_name(&self, server: &str, id: &str) -> Option<(String, bool)> {
        let (server, _, _) = self.place(server)?;
        if let Some(channel) = server.text_channels.iter().find(|channel| channel.id == id) {
            return Some((channel.name.clone(), true));
        }
        server
            .voice_channels
            .iter()
            .chain(server.threads.iter())
            .find(|channel| channel.id == id)
            .map(|channel| channel.name.clone())
            .or_else(|| {
                server
                    .categories
                    .get(id)
                    .map(|category| category.name.clone())
            })
            .map(|name| (name, false))
    }

    fn role_name(&self, server: &str, role: &str) -> Option<String> {
        let (server, _, _) = self.place(server)?;
        server.role_names.get(role).cloned()
    }

    fn emoji_name(&self, server: &str, emoji: &str) -> Option<String> {
        let (server, _, _) = self.place(server)?;
        server
            .emojis
            .iter()
            .find(|known| known.id == emoji)
            .map(|known| known.name.clone())
    }

    fn settings_channels(&self, server: &str, voice: bool) -> Vec<(String, String)> {
        let Some((known, _, _)) = self.place(server) else {
            return vec![];
        };
        let channels = if voice {
            &known.voice_channels
        } else {
            &known.text_channels
        };
        let mut found: Vec<_> = channels
            .iter()
            .filter(|channel| voice || (channel.forum.is_none() && !channel.announcement))
            .collect();
        found.sort_by_key(|channel| (channel.position, channel.id.as_str()));
        found
            .into_iter()
            .map(|channel| (channel.id.clone(), channel.name.clone()))
            .collect()
    }

    fn voice_channels(&self, place: &str) -> Vec<(String, String)> {
        let Some((server, _, _)) = self.place(place) else {
            return vec![];
        };
        server
            .voice_channels
            .iter()
            .map(|channel| (room_id(&server.id, &channel.id), channel.name.clone()))
            .collect()
    }

    fn in_category(&self, category: &str) -> Vec<String> {
        let Some((server, Some(category), _)) = self.place(category) else {
            return vec![];
        };
        server
            .text_channels
            .iter()
            .chain(&server.voice_channels)
            .filter(|channel| channel.parent.as_deref() == Some(category))
            .map(|channel| room_id(&server.id, &channel.id))
            .collect()
    }
}
