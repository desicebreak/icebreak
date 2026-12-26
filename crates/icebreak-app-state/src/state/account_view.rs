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
    /// Keeps `view` as its account's, and gives back the one it replaces.
    pub fn keep_view(&mut self, view: Arc<AccountView>) -> Option<Arc<AccountView>> {
        let account = self.account_on_mut(view.network);
        account.online = view.online();
        account.view.replace(view)
    }

    /// What the Discord account's view says of the account and its people,
    /// where it changed since `before`.
    pub fn show_discord_view(&mut self, before: Option<&AccountView>, view: &AccountView) {
        let discord = self.discord_mut();
        match &view.status {
            Connection::Stopped { reason, relink } => {
                if !discord
                    .stopped
                    .as_ref()
                    .is_some_and(|stopped| stopped.relink == *relink && stopped.reason == *reason)
                {
                    discord.stopped = Some(DiscordStopped {
                        reason: reason.clone(),
                        relink: *relink,
                        seen: false,
                    });
                }
            }
            _ => discord.stopped = None,
        }
        discord.presence = view.presence;
        let mut people = false;
        if fresh(before.map(|before| &before.friends), &view.friends) {
            discord.friend_ids = view.friends.clone();
            people = true;
        }
        if fresh(before.map(|before| &before.blocked), &view.blocked) {
            discord.blocked = view.blocked.clone();
            people = true;
        }
        if fresh(
            before.map(|before| &before.ignored_list),
            &view.ignored_list,
        ) {
            discord.ignored_list = view.ignored_list.clone();
            people = true;
        }
        if fresh(before.map(|before| &before.friend_list), &view.friend_list) {
            discord.friends = view.friend_list.clone();
            people = true;
        }
        if fresh(
            before.map(|before| &before.friend_requests),
            &view.friend_requests,
        ) {
            discord.friend_requests = view.friend_requests.clone();
            people = true;
        }
        let favorites = fresh(before.map(|before| &before.favorites), &view.favorites);
        if favorites {
            discord.favorites = view.favorites.clone();
            discord.favorites_visible = view.favorites_visible;
            discord.favorites_muted = view.favorites_muted;
        }
        if fresh(before.map(|before| &before.ignored), &view.ignored) {
            discord.ignored = view.ignored.clone();
        }
        if discord.custom_status != view.custom_status {
            discord.custom_status.clone_from(&view.custom_status);
        }
        discord.show_game = view.show_game;
        discord.soundboard_volume = view.soundboard_volume;
        if fresh(before.map(|before| &before.join_sounds), &view.join_sounds) {
            discord.join_sounds = view.join_sounds.clone();
        }
        if fresh(before.map(|before| &before.activities), &view.activities) {
            discord.activities = view.activities.clone();
        }
        // Views come often; the game rarely changes.
        if discord.playing != view.playing {
            discord.playing.clone_from(&view.playing);
        }
        if favorites {
            self.list_changes = self.list_changes.wrapping_add(1);
        }
        if view.changes.privacy
            && let Some(dialog) = self.server_privacy.as_mut()
            && !dialog.saving
            && let Some(privacy) = view.directory.server_privacy(&dialog.server)
        {
            dialog.privacy = privacy;
        }
        if people {
            self.people_changed();
        }
        if view.changes.categories {
            self.category_changes = self.category_changes.wrapping_add(1);
        }
    }
}
