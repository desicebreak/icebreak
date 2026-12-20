//! An account's view, kept: each view its network publishes goes into the
//! state the window draws, list by list, only where it changed. A view
//! shares each list that didn't change with the view before, so comparing
//! them is comparing addresses.

use super::*;
use icebreak_protocol::chat::{AccountView, Connection};

/// Whether `now` is another list than `before`'s.
fn fresh<T: ?Sized>(before: Option<&Arc<T>>, now: &Arc<T>) -> bool {
    before.is_none_or(|before| !Arc::ptr_eq(before, now))
}

impl AppState {
    /// Keeps `view` as its network's, Matrix's first as its lists show
    /// first, and gives back the one it replaces.
    pub fn keep_view(&mut self, view: Arc<AccountView>) -> Option<Arc<AccountView>> {
        if let Some(held) = self
            .views
            .iter_mut()
            .find(|held| held.network == view.network)
        {
            return Some(std::mem::replace(held, view));
        }
        let at = if view.network == Network::Matrix {
            0
        } else {
            self.views.len()
        };
        self.views.insert(at, view);
        None
    }

    /// What the Discord account's view says of the account and its people,
    /// where it changed since `before`.
    pub fn show_discord_view(&mut self, before: Option<&AccountView>, view: &AccountView) {
        self.discord_online = view.online();
        self.discord_stopped = match &view.status {
            Connection::Stopped { reason, relink } => Some(DiscordStopped {
                reason: reason.clone(),
                relink: *relink,
            }),
            _ => None,
        };
        self.discord_presence = view.presence;
        let mut people = false;
        if fresh(before.map(|before| &before.friends), &view.friends) {
            self.discord_friends = view.friends.clone();
            people = true;
        }
        if fresh(before.map(|before| &before.blocked), &view.blocked) {
            self.discord_blocked = view.blocked.clone();
            people = true;
        }
        if fresh(
            before.map(|before| &before.ignored_list),
            &view.ignored_list,
        ) {
            self.discord_ignored_list = view.ignored_list.clone();
            people = true;
        }
        if fresh(before.map(|before| &before.favorites), &view.favorites) {
            self.channel_favorites = view.favorites.clone();
            self.favorites_visible = view.favorites_visible;
            self.favorites_muted = view.favorites_muted;
            self.list_changes = self.list_changes.wrapping_add(1);
        }
        if view.changes.privacy
            && let Some(dialog) = self.server_privacy.as_mut()
            && !dialog.saving
            && let Some(privacy) = view.directory.server_privacy(&dialog.server)
        {
            dialog.privacy = privacy;
        }
        self.discord_ignored = view.ignored.clone();
        if fresh(before.map(|before| &before.friend_list), &view.friend_list) {
            self.friends = view.friend_list.clone();
            people = true;
        }
        self.custom_status.clone_from(&view.custom_status);
        self.discord_show_game = view.show_game;
        self.soundboard_volume = view.soundboard_volume;
        if fresh(before.map(|before| &before.join_sounds), &view.join_sounds) {
            self.join_sounds = view.join_sounds.clone();
        }
        if fresh(before.map(|before| &before.activities), &view.activities) {
            self.discord_activities = view.activities.clone();
        }
        // Views come often; the game rarely changes.
        if self.discord_playing != view.playing {
            self.discord_playing.clone_from(&view.playing);
        }
        if fresh(
            before.map(|before| &before.friend_requests),
            &view.friend_requests,
        ) {
            self.friend_requests = view.friend_requests.clone();
            people = true;
        }
        if people {
            self.people_changed();
        }
        if view.changes.categories {
            self.category_changes = self.category_changes.wrapping_add(1);
        }
    }
}
