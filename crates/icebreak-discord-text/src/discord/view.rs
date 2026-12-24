//! Each snapshot the service publishes, as the [`AccountView`] the app
//! shows: built on the session's task, off the UI thread, sharing every
//! list that didn't change with the view before.

use icebreak_model::{
    chat::{
        AccountPresence, Blocked, ChannelFavorite, CustomStatus, Friend, FriendRequest, Nameplate,
        Playing,
    },
    directory::Directory,
    voice::JoinSound,
};
use icebreak_protocol::chat::{AccountView, Connection, OwnAccount, ViewChanges};

use super::*;
use icebreak_discord_api::service::Status;

/// What the views are built from: the rooms listed so far, the
/// preference they're listed by, and the last snapshot and its view.
#[derive(Default)]
pub struct Views {
    index: Index,
    show_hidden: bool,
    last: Option<(Arc<Snapshot>, Arc<AccountView>)>,
}

impl Views {
    /// Lists channels hidden from this account, locked, or not; the view
    /// of the last snapshot again when that changes it.
    pub fn show_hidden(&mut self, show: bool) -> Option<Arc<AccountView>> {
        if self.show_hidden == show {
            return None;
        }
        self.show_hidden = show;
        let (snapshot, _) = self.last.as_ref()?;
        let snapshot = snapshot.clone();
        Some(self.build(snapshot))
    }

    /// The view of `snapshot`.
    pub fn build(&mut self, snapshot: Arc<Snapshot>) -> Arc<AccountView> {
        let _span = tracing::debug_span!(target: "icebreak::account_view", "build").entered();
        self.index.update(&snapshot, self.show_hidden);
        let (earlier, before) = match &self.last {
            Some((earlier, before)) => (Some(&**earlier), Some(&**before)),
            None => (None, None),
        };
        // The tracker shares each list between snapshots while it stays the
        // same, so the view before has it made already.
        let kept = |same: fn(&Snapshot, &Snapshot) -> bool| {
            earlier
                .zip(before)
                .filter(|(earlier, _)| same(earlier, &snapshot))
                .map(|(_, before)| before)
        };
        let view = AccountView {
            network: Network::Discord,
            status: match &snapshot.status {
                Status::Connecting => Connection::Connecting,
                Status::Online => Connection::Online,
                Status::Offline(reason) => Connection::Offline(reason.clone()),
                Status::Stopped { reason, relink } => Connection::Stopped {
                    reason: reason.clone(),
                    relink: *relink,
                },
            },
            user: snapshot.user_id.clone(),
            account: snapshot.account.as_ref().map(|account| OwnAccount {
                name: account.name.clone(),
                username: account.username.clone(),
                avatar: account.avatar.clone(),
                decoration: account.decoration.clone(),
                nameplate: account.nameplate.clone().map(Nameplate::from),
                premium: account.premium_type,
                mfa: account.mfa_enabled,
                email: account.has_email,
                adult: account.nsfw_allowed,
            }),
            presence: AccountPresence::from_wire(&snapshot.presence),
            custom_status: snapshot.custom_status.as_ref().map(|custom| CustomStatus {
                text: custom.text.clone(),
                emoji: custom.emoji_name.clone(),
                emoji_id: custom.emoji_id.clone(),
                expires_at_ms: custom.expires_at_ms,
            }),
            rooms: shared(before.map(|before| &before.rooms), self.index.rooms()),
            servers: shared(before.map(|before| &before.servers), self.index.servers()),
            friends: snapshot.friends.clone(),
            friend_list: match kept(|a, b| Arc::ptr_eq(&a.friend_list, &b.friend_list)) {
                Some(before) => before.friend_list.clone(),
                None => snapshot.friend_list.iter().map(friend).collect(),
            },
            friend_requests: match kept(|a, b| Arc::ptr_eq(&a.friend_requests, &b.friend_requests))
            {
                Some(before) => before.friend_requests.clone(),
                None => snapshot
                    .friend_requests
                    .iter()
                    .map(|request| FriendRequest {
                        id: request.user_id.clone(),
                        name: request.name.clone(),
                        avatar: Some(request.avatar.clone()),
                        incoming: request.incoming,
                        spam: request.spam,
                    })
                    .collect(),
            },
            blocked: match kept(|a, b| Arc::ptr_eq(&a.blocked_list, &b.blocked_list)) {
                Some(before) => before.blocked.clone(),
                None => snapshot.blocked_list.iter().map(blocked).collect(),
            },
            ignored: snapshot.ignored.clone(),
            ignored_list: match kept(|a, b| Arc::ptr_eq(&a.ignored_list, &b.ignored_list)) {
                Some(before) => before.ignored_list.clone(),
                None => snapshot.ignored_list.iter().map(blocked).collect(),
            },
            favorites: match kept(|a, b| Arc::ptr_eq(&a.favorites, &b.favorites)) {
                Some(before) => before.favorites.clone(),
                None => snapshot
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
                    .collect(),
            },
            favorites_visible: snapshot.favorites.shown(),
            favorites_muted: snapshot.favorites.muted,
            join_sounds: match kept(|a, b| Arc::ptr_eq(&a.join_sounds, &b.join_sounds)) {
                Some(before) => before.join_sounds.clone(),
                None => snapshot
                    .join_sounds
                    .iter()
                    .map(|join| JoinSound {
                        server: join.server.clone(),
                        sound: join.sound.clone(),
                        guild: join.guild.clone(),
                    })
                    .collect(),
            },
            soundboard_volume: snapshot
                .soundboard_volume
                .unwrap_or(icebreak_discord_proto::soundboard::DEFAULT_VOLUME),
            playing: snapshot.playing.as_deref().map(|playing| Playing {
                name: playing.name.clone(),
                started_ms: playing.started_ms,
            }),
            show_game: snapshot.show_game,
            activities: snapshot.own_activities.clone(),
            connections_changed: snapshot.connections_changed,
            signed_in: None,
            changes: changes(earlier, &snapshot),
            directory: snapshot.clone() as Arc<dyn Directory>,
        };
        let view = Arc::new(view);
        self.last = Some((snapshot, view.clone()));
        view
    }
}

/// The list before when `now` holds the same items, else `now` as a list.
fn shared<'a, T: 'a>(
    before: Option<&Arc<[Arc<T>]>>,
    mut now: impl Iterator<Item = &'a Arc<T>>,
) -> Arc<[Arc<T>]> {
    let Some(before) = before else {
        return now.cloned().collect();
    };
    let mut index = 0;
    while let Some(item) = now.next() {
        if let Some(prev) = before.get(index)
            && Arc::ptr_eq(prev, item)
        {
            index += 1;
            continue;
        }
        let mut items = Vec::with_capacity(before.len().max(index + 1));
        items.extend(before[..index].iter().cloned());
        items.push(item.clone());
        items.extend(now.cloned());
        return items.into();
    }
    if index == before.len() {
        before.clone()
    } else {
        before[..index].iter().cloned().collect()
    }
}

/// What changed in the servers since `earlier`: their categories and
/// roles, emoji and stickers, each shared between snapshots while the
/// same; and the account's privacy settings.
fn changes(earlier: Option<&Snapshot>, now: &Snapshot) -> ViewChanges {
    let Some(earlier) = earlier else {
        return ViewChanges {
            categories: true,
            emoji: true,
            stickers: true,
            privacy: true,
        };
    };
    let len_diff = now.servers.len() != earlier.servers.len();
    let mut categories = len_diff;
    let mut emoji = len_diff;
    let mut stickers = len_diff;
    if !len_diff {
        for (now, then) in now.servers.iter().zip(&earlier.servers) {
            if now.id != then.id {
                categories = true;
                emoji = true;
                stickers = true;
                break;
            }
            if !categories
                && (!Arc::ptr_eq(&now.categories, &then.categories)
                    || !Arc::ptr_eq(&now.roles, &then.roles))
            {
                categories = true;
            }
            if !emoji && !Arc::ptr_eq(&now.emojis, &then.emojis) {
                emoji = true;
            }
            if !stickers && !Arc::ptr_eq(&now.stickers, &then.stickers) {
                stickers = true;
            }
            if categories && emoji && stickers {
                break;
            }
        }
    }
    ViewChanges {
        categories,
        emoji,
        stickers,
        privacy: !Arc::ptr_eq(&earlier.privacy, &now.privacy),
    }
}

fn friend(friend: &icebreak_discord_proto::snapshot::Friend) -> Friend {
    Friend {
        tag: super::server_tag(friend.tag.clone()),
        id: friend.user_id.clone(),
        name: friend.name.clone(),
        nickname: friend.nickname.clone(),
        avatar: Some(friend.avatar.clone()),
        decoration: friend.decoration.clone(),
        presence: friend.presence.map(presence),
        activity: friend.activity.clone(),
        activities: friend.activities.clone(),
        since: friend.since,
        style: friend.style.map(|style| Arc::new(style.into())),
    }
}

fn blocked(blocked: &icebreak_discord_proto::snapshot::BlockedUser) -> Blocked {
    Blocked {
        id: blocked.user_id.clone(),
        name: blocked.name.clone(),
        username: blocked.username.clone(),
        avatar: Some(blocked.avatar.clone()),
    }
}
