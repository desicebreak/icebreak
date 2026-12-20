//! The linked Discord account: what a Discord snapshot says about the account and its lists.
#![cfg_attr(
    not(feature = "discord"),
    allow(unused_imports, reason = "most of this file only builds with Discord")
)]

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_expressions::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::prelude::*;
use icebreak_model::chat::{Blocked, CustomStatus, Friend, FriendRequest, Playing, ServerPrivacy};
use icebreak_protocol::chat::Alert;

#[doc(hidden)]
pub trait DiscordSnapshots {
    fn list_discord(&mut self) -> Vec<Effect>;
    /// Shows what a Discord snapshot says about the account and its lists.
    #[cfg(feature = "discord")]
    fn show_snapshot(
        &mut self,
        snapshot: Arc<icebreak_discord_api::service::Snapshot>,
    ) -> Vec<Effect>;
}

#[cfg(feature = "discord")]
trait DiscordAccountHelpers {
    /// Fetches every server's icon into the disk cache ahead of the sticker
    /// and emoji pickers, whose rails show them all: each is a small picture,
    /// and asking for them as a picker opens leaves the rail blank meanwhile.
    #[cfg(feature = "discord")]
    fn prefetch_server_icons(&mut self) -> Option<Effect>;
    /// Warms the account's custom emoji cache even if avatars or some emoji
    /// were cached already. The URL set shared with the picker also catches
    /// emoji added by a later snapshot without queuing the old ones again.
    #[cfg(feature = "discord")]
    fn prefetch_emoji(&mut self) -> Vec<Effect>;
}

/// A DM call that started ringing this account: the room, the caller (id
/// and name) when known, and whether it is a group's call.
#[cfg(feature = "plugins")]
type RingingCall = (String, Option<(String, String)>, bool);

impl DiscordSnapshots for Application {
    fn list_discord(&mut self) -> Vec<Effect> {
        #[allow(unused_mut, reason = "only builds with Discord add to it")]
        let mut effects = vec![];
        #[cfg(feature = "discord")]
        if let Some(snapshot) = &self.discord {
            let rung: Vec<String> = self
                .discord_index
                .rooms()
                .filter(|room| room.incoming)
                .map(|room| room.id.clone())
                .collect();
            self.discord_index
                .update(snapshot, self.state.show_hidden_channels);
            // A call that starts ringing this account notifies once, unless
            // it's set to Do Not Disturb or a plugin keeps the room's calls
            // quiet; plugins hear of it either way.
            let silent = self.state.do_not_disturb();
            #[cfg(feature = "plugins")]
            let mut started: Vec<RingingCall> = Vec::new();
            for room in self.discord_index.rooms() {
                #[cfg(feature = "plugins")]
                let quiet = self.state.plugin_quiet_calls.contains(&room.id);
                #[cfg(not(feature = "plugins"))]
                let quiet = false;
                if room.incoming
                    && !rung.contains(&room.id)
                    && self.state.voice.room.as_ref() != Some(&room.id)
                {
                    #[cfg(feature = "plugins")]
                    started.push((
                        room.id.clone(),
                        room.people
                            .first()
                            .map(|caller| (caller.id.clone(), caller.name.clone())),
                        room.person.is_none(),
                    ));
                }
                if room.incoming
                    && !silent
                    && !quiet
                    && !rung.contains(&room.id)
                    && self.state.voice.room.as_ref() != Some(&room.id)
                {
                    let caller = room.people.first();
                    effects.push(Effect::Notify(Alert {
                        plugin: None,
                        room: room.id.clone(),
                        title: room.name.clone(),
                        body: match caller {
                            Some(caller) if room.person.is_none() => {
                                format!("{} is calling", caller.name)
                            }
                            _ => "Incoming call".into(),
                        },
                        picture: room
                            .avatar
                            .as_ref()
                            .and_then(|avatar| self.state.pictures.get(avatar).cloned()),
                        call: true,
                        mention: false,
                        quiet: false,
                        volume: None,
                    }));
                }
            }
            #[cfg(feature = "plugins")]
            for (room, caller, group) in started {
                self.plugins_call_incoming(room, caller, group);
            }
        }
        effects.extend(self.show_lists());
        effects
    }

    #[cfg(feature = "discord")]
    fn show_snapshot(
        &mut self,
        snapshot: Arc<icebreak_discord_api::service::Snapshot>,
    ) -> Vec<Effect> {
        let connections_changed = snapshot.connections_changed;
        self.state.discord_online =
            snapshot.status == icebreak_discord_api::service::Status::Online;
        self.state.discord_stopped = match &snapshot.status {
            icebreak_discord_api::service::Status::Stopped { reason, relink } => {
                Some(icebreak_app_state::DiscordStopped {
                    reason: reason.clone(),
                    relink: *relink,
                })
            }
            _ => None,
        };
        // The account is ready when Discord's gateway first says so, which is
        // the moment `startup_timing` measures to.
        if self.state.discord_online {
            icebreak_app_state::startup::ready();
            #[cfg(feature = "plugins")]
            self.plugins_startup_timing();
        }
        if let Some(account) = &snapshot.account {
            self.state.account_username =
                Some(account.username.clone()).filter(|name| !name.is_empty());
            self.describe_active_account(&account.username, &account.name, &account.avatar);
        }
        // Without Matrix, the account is Discord's.
        #[cfg(not(feature = "matrix"))]
        {
            use icebreak_discord_api::service::Status;
            self.state.online = self.state.discord_online;
            if let Some(account) = &snapshot.account {
                self.state.account_name = Some(account.name.clone());
                self.state.account_avatar = Some(account.avatar.clone());
                self.state
                    .account_decoration
                    .clone_from(&account.decoration);
                self.state.account_nameplate = account.nameplate.clone().map(Into::into);
            }
            self.state.account_status = Some(match &snapshot.status {
                Status::Online => "Online".into(),
                Status::Connecting => "Connecting to Discord...".into(),
                Status::Offline(reason) | Status::Stopped { reason, .. } => reason.clone(),
            });
        }
        self.state.discord_linked = true;
        // Set the initial destination before the room index can select a DM.
        if self.state.discord_user.is_none()
            && snapshot.user_id.is_some()
            && self.state.navigation == Navigation::DirectMessages
            && self.state.selected.is_none()
            && self.state.dm_screen.is_none()
            && self.pending_open.is_none()
        {
            self.state.dm_screen = Some(DmScreen::Friends);
        }
        if self.state.discord_user != snapshot.user_id {
            self.forget_activity_links();
        }
        self.state.discord_user.clone_from(&snapshot.user_id);
        #[cfg(feature = "plugins")]
        if let Some(user) = self.state.discord_user.clone()
            && let Some(trusted) = self.plugin_account_waiting.take()
        {
            self.plugins_account_ready(&user, trusted);
        }
        self.state.discord_presence =
            icebreak_model::chat::AccountPresence::from_wire(&snapshot.presence);
        if !Arc::ptr_eq(&self.state.discord_friends, &snapshot.friends) {
            self.state.discord_friends = snapshot.friends.clone();
            self.state.people_changed();
        }
        use icebreak_discord_api::service::Snapshot;
        // The tracker shares each list of people between snapshots while it
        // stays the same, so one the last snapshot shared shows already.
        let earlier = self.discord.as_deref();
        let changed = |same: fn(&Snapshot, &Snapshot) -> bool| {
            earlier.is_none_or(|earlier| !same(earlier, &snapshot))
        };
        if changed(|a, b| Arc::ptr_eq(&a.blocked_list, &b.blocked_list)) {
            self.state.discord_blocked = snapshot
                .blocked_list
                .iter()
                .map(|blocked| Blocked {
                    id: blocked.user_id.clone(),
                    name: blocked.name.clone(),
                    username: blocked.username.clone(),
                    avatar: Some(blocked.avatar.clone()),
                })
                .collect();
            self.state.people_changed();
        }
        if changed(|a, b| Arc::ptr_eq(&a.ignored_list, &b.ignored_list)) {
            self.state.discord_ignored_list = snapshot
                .ignored_list
                .iter()
                .map(|ignored| Blocked {
                    id: ignored.user_id.clone(),
                    name: ignored.name.clone(),
                    username: ignored.username.clone(),
                    avatar: Some(ignored.avatar.clone()),
                })
                .collect();
            self.state.people_changed();
        }
        if changed(|a, b| Arc::ptr_eq(&a.favorites, &b.favorites)) {
            self.state.channel_favorites = snapshot
                .favorites
                .entries
                .iter()
                .map(|entry| ChannelFavorite {
                    id: entry.id.to_string(),
                    name: entry.nickname.clone(),
                    category: entry.kind == 2,
                    reference: entry.kind == 1,
                    parent: entry.parent_id.to_string(),
                    position: entry.position,
                    collapsed: entry.collapsed,
                })
                .collect();
            self.state.favorites_visible = snapshot.favorites.shown();
            self.state.favorites_muted = snapshot.favorites.muted;
            self.state.list_changes = self.state.list_changes.wrapping_add(1);
        }
        if changed(|a, b| Arc::ptr_eq(&a.privacy, &b.privacy))
            && let Some(dialog) = self.state.server_privacy.as_mut()
            && !dialog.saving
            && let Some(guild) = discord::parse_server(&dialog.server)
        {
            let p = snapshot.privacy.for_server(guild);
            dialog.privacy = ServerPrivacy {
                direct_messages: p.direct_messages,
                message_requests: p.message_requests,
                activity_status: p.activity_status,
                activity_joining: p.activity_joining,
            };
        }
        self.state.discord_ignored = snapshot.ignored.clone();
        self.state.discord_names = Some(snapshot.names.clone());
        if changed(|a, b| Arc::ptr_eq(&a.friend_list, &b.friend_list)) {
            self.state.friends = snapshot
                .friend_list
                .iter()
                .map(|friend| Friend {
                    id: friend.user_id.clone(),
                    name: friend.name.clone(),
                    nickname: friend.nickname.clone(),
                    avatar: Some(friend.avatar.clone()),
                    decoration: friend.decoration.clone(),
                    presence: friend.presence.map(discord::presence),
                    activity: friend.activity.clone(),
                    activities: friend.activities.clone(),
                    since: friend.since,
                    style: friend.style.map(|style| Arc::new(style.into())),
                })
                .collect();
            self.state.people_changed();
        }
        self.state.custom_status = snapshot.custom_status.as_ref().map(|custom| CustomStatus {
            text: custom.text.clone(),
            emoji: custom.emoji_name.clone(),
            emoji_id: custom.emoji_id.clone(),
            expires_at_ms: custom.expires_at_ms,
        });
        self.state.discord_show_game = snapshot.show_game;
        self.state.soundboard_volume = snapshot
            .soundboard_volume
            .unwrap_or(icebreak_discord_proto::soundboard::DEFAULT_VOLUME);
        if changed(|a, b| Arc::ptr_eq(&a.join_sounds, &b.join_sounds)) {
            self.state.join_sounds = snapshot
                .join_sounds
                .iter()
                .map(|join| JoinSound {
                    server: join.server.clone(),
                    sound: join.sound.clone(),
                    guild: join.guild.clone(),
                })
                .collect();
        }
        if changed(|a, b| Arc::ptr_eq(&a.own_activities, &b.own_activities)) {
            self.state.discord_activities = snapshot.own_activities.clone();
        }
        let playing = snapshot.playing.as_deref();
        // Snapshots come often; the game rarely changes.
        let shown = self.state.discord_playing.as_ref();
        if shown.map(|shown| (shown.name.as_str(), shown.started_ms))
            != playing.map(|playing| (playing.name.as_str(), playing.started_ms))
        {
            self.state.discord_playing = playing.map(|playing| Playing {
                name: playing.name.clone(),
                started_ms: playing.started_ms,
            });
        }
        if changed(|a, b| Arc::ptr_eq(&a.friend_requests, &b.friend_requests)) {
            self.state.friend_requests = snapshot
                .friend_requests
                .iter()
                .map(|request| FriendRequest {
                    id: request.user_id.clone(),
                    name: request.name.clone(),
                    avatar: Some(request.avatar.clone()),
                    incoming: request.incoming,
                    spam: request.spam,
                })
                .collect();
            self.state.people_changed();
        }
        // The earlier snapshot still holds its servers' categories and roles,
        // so sharing them means nothing about them changed.
        let changed = self.discord.as_ref().is_none_or(|earlier| {
            snapshot.servers.len() != earlier.servers.len()
                || snapshot
                    .servers
                    .iter()
                    .zip(&earlier.servers)
                    .any(|(now, then)| {
                        now.id != then.id
                            || !Arc::ptr_eq(&now.categories, &then.categories)
                            || !Arc::ptr_eq(&now.roles, &then.roles)
                    })
        });
        if changed {
            self.state.category_changes = self.state.category_changes.wrapping_add(1);
        }
        let emoji_changed = self.discord.as_ref().is_none_or(|earlier| {
            snapshot.servers.len() != earlier.servers.len()
                || snapshot
                    .servers
                    .iter()
                    .zip(&earlier.servers)
                    .any(|(now, then)| now.id != then.id || !Arc::ptr_eq(&now.emojis, &then.emojis))
        });
        let stickers_changed = self.discord.as_ref().is_none_or(|earlier| {
            snapshot.servers.len() != earlier.servers.len()
                || snapshot
                    .servers
                    .iter()
                    .zip(&earlier.servers)
                    .any(|(now, then)| {
                        now.id != then.id || !Arc::ptr_eq(&now.stickers, &then.stickers)
                    })
        });
        self.discord = Some(snapshot);
        let mut effects = self.list_discord();
        self.refresh_browse();
        effects.extend(self.follow_server_settings());
        effects.extend(self.follow_channel_settings());
        effects.extend(self.mark_discord_read());
        effects.extend(self.mark_aside_read());
        // Posts that came to the forum on screen want their first messages.
        effects.extend(self.ask_starters());
        if emoji_changed {
            self.emoji_cache_current = false;
            effects.extend(self.prefetch_emoji());
        }
        effects.extend(self.prefetch_gifs());
        effects.extend(self.prefetch_server_icons());
        // The sticker picker's default packs, their pictures fetched ahead,
        // so it opens at once.
        effects.extend(self.load_sticker_packs());
        // Every server's stickers come with the snapshot, as Discord's client
        // reads them from READY: their pictures are fetched ahead as a list
        // comes or changes, and an open picker lists what changed.
        if stickers_changed {
            if self.state.stickers.open {
                self.follow_sticker_server();
            }
            effects.extend(self.prefetch_stickers());
        }
        effects.extend(self.ask_activity());
        effects.extend(self.connections_changed(connections_changed));
        effects
    }
}

#[cfg(feature = "discord")]
impl DiscordAccountHelpers for Application {
    #[cfg(feature = "discord")]
    fn prefetch_server_icons(&mut self) -> Option<Effect> {
        let prefetched = &mut self.server_icons_prefetched;
        let icons: Vec<String> = self
            .discord
            .as_ref()?
            .servers
            .iter()
            .filter_map(|server| server.icon.as_ref())
            .filter_map(|url| {
                if url.is_empty() || prefetched.contains(url) {
                    return None;
                }
                prefetched.insert(url.clone());
                (!icebreak_discord_api::cache::picture_is_kept(url)).then(|| url.clone())
            })
            .collect();
        (!icons.is_empty()).then_some(Effect::Backend(Command::Discord(
            DiscordCommand::PrefetchPictures(icons),
        )))
    }

    #[cfg(feature = "discord")]
    fn prefetch_emoji(&mut self) -> Vec<Effect> {
        self.cache_emoji_pictures()
    }
}
