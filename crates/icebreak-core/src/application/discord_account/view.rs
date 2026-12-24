//! The linked Discord account's view: what it says of the account, and
//! what the app asks for after it, such as unread marks, pictures fetched
//! ahead and the settings dialogs that follow a server.

use crate::application::network_taps::with_network;
use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_expressions::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::prelude::*;
use icebreak_protocol::chat::AccountView;

#[doc(hidden)]
pub trait DiscordViews {
    /// Shows what the Discord account's view says about the account and
    /// its people, where it changed since `before`.
    fn show_discord_account(&mut self, before: Option<&AccountView>, view: &AccountView);
    /// Fills the card from the Discord account's view, where the window
    /// signed in with Discord: its account, and its connection as the
    /// session's.
    fn show_discord_card(&mut self, view: &AccountView);
    /// What the app asks for after a Discord view is shown.
    fn follow_discord_view(&mut self, view: &AccountView) -> Vec<Effect>;
}

#[doc(hidden)]
pub(crate) trait DiscordViewSince {
    /// What the app asks for after a Discord view replaces `before`.
    fn follow_discord_view_since(
        &mut self,
        before: Option<&AccountView>,
        view: &AccountView,
    ) -> Vec<Effect>;
}

trait DiscordAccountHelpers {
    /// Fetches every server's icon into the disk cache ahead of the sticker
    /// and emoji pickers, whose rails show them all: each is a small picture,
    /// and asking for them as a picker opens leaves the rail blank meanwhile.
    fn prefetch_server_icons(&mut self) -> Option<Effect>;
}

impl DiscordViews for Application {
    fn show_discord_account(&mut self, before: Option<&AccountView>, view: &AccountView) {
        self.state.show_discord_view(before, view);
        // The account is ready when Discord's gateway first says so, which is
        // the moment `startup_timing` measures to.
        if self.state.discord().online {
            icebreak_app_state::startup::ready();
            #[cfg(feature = "plugins")]
            self.plugins_startup_timing();
        }
        if let Some(account) = &view.account {
            let username = (!account.username.is_empty()).then_some(account.username.as_str());
            if self.state.discord().username.as_deref() != username {
                self.state.discord_mut().username = username.map(str::to_owned);
            }
            self.describe_active_account(&account.username, &account.name, &account.avatar);
        }
        if self.state.primary().network == Network::Discord {
            self.show_discord_card(view);
        }
        self.state.discord_mut().linked = true;
        // Set the initial destination before the room index can select a DM.
        if self.state.discord().user.is_none()
            && view.user.is_some()
            && self.state.navigation == Navigation::DirectMessages
            && self.state.selected.is_none()
            && self.state.dm_screen.is_none()
            && self.pending_open.is_none()
        {
            self.state.dm_screen = Some(DmScreen::Friends);
        }
        if self.state.discord().user != view.user {
            self.forget_activity_links();
            self.state.discord_mut().user.clone_from(&view.user);
        }
        #[cfg(feature = "plugins")]
        if let Some(user) = self.state.discord().user.clone()
            && let Some(trusted) = self.plugin_account_waiting.take()
        {
            self.plugins_account_ready(&user, trusted);
        }
    }

    fn show_discord_card(&mut self, view: &AccountView) {
        use icebreak_protocol::chat::Connection;
        self.state.online = self.state.discord().online;
        let discord = self.state.discord_mut();
        if let Some(account) = &view.account {
            if discord.name.as_deref() != Some(account.name.as_str()) {
                discord.name = Some(account.name.clone());
            }
            if discord.avatar.as_deref() != Some(account.avatar.as_str()) {
                discord.avatar = Some(account.avatar.clone());
            }
            if discord.decoration != account.decoration {
                discord.decoration.clone_from(&account.decoration);
            }
            if discord.nameplate != account.nameplate {
                discord.nameplate.clone_from(&account.nameplate);
            }
        }
        let status = match &view.status {
            Connection::Online => "Online",
            Connection::Connecting => "Connecting to Discord...",
            Connection::Offline(reason) | Connection::Stopped { reason, .. } => reason.as_str(),
        };
        if discord.status.as_deref() != Some(status) {
            discord.status = Some(status.to_owned());
        }
    }

    fn follow_discord_view(&mut self, view: &AccountView) -> Vec<Effect> {
        self.follow_discord_view_since(None, view)
    }
}

impl DiscordViewSince for Application {
    fn follow_discord_view_since(
        &mut self,
        before: Option<&AccountView>,
        view: &AccountView,
    ) -> Vec<Effect> {
        let rooms_changed = before.is_none_or(|before| !Arc::ptr_eq(&before.rooms, &view.rooms));
        let servers_changed =
            before.is_none_or(|before| !Arc::ptr_eq(&before.servers, &view.servers));
        let directory_changed = before.is_none_or(|before| {
            !std::ptr::addr_eq(Arc::as_ptr(&before.directory), Arc::as_ptr(&view.directory))
        });
        let online_changed = before.is_none_or(|before| before.online() != view.online());
        let mut effects = vec![];
        if self.state.browse.is_some()
            && (rooms_changed
                || servers_changed
                || directory_changed
                || view.changes.categories
                || online_changed)
        {
            self.refresh_browse();
        }
        if self.state.server_settings.is_some()
            && (servers_changed
                || directory_changed
                || view.changes.categories
                || view.changes.emoji
                || online_changed)
        {
            effects.extend(self.follow_server_settings());
        }
        if self.state.channel_settings.is_some()
            && (rooms_changed
                || servers_changed
                || directory_changed
                || view.changes.categories
                || online_changed)
        {
            effects.extend(self.follow_channel_settings());
        }
        effects.extend(self.mark_discord_read());
        effects.extend(self.mark_aside_read());
        // Posts that came to the forum on screen want their first messages.
        if self.state.forum.is_some() && (rooms_changed || directory_changed || online_changed) {
            effects.extend(self.ask_starters());
        }
        // The account's custom emoji cache, warmed even if avatars or some
        // emoji were cached already. The URL set shared with the picker
        // also catches emoji added by a later view without queuing the old
        // ones again.
        if view.changes.emoji {
            self.emoji_cache_current = false;
            effects.extend(self.cache_emoji_pictures());
        }
        effects.extend(self.prefetch_gifs());
        if servers_changed {
            effects.extend(self.prefetch_server_icons());
        }
        // The sticker picker's default packs, their pictures fetched ahead,
        // so it opens at once.
        effects.extend(self.load_sticker_packs());
        // Every server's stickers come with the view, as Discord's client
        // reads them from READY: their pictures are fetched ahead as a list
        // comes or changes, and an open picker lists what changed.
        if view.changes.stickers {
            if self.state.stickers.open {
                self.follow_sticker_server();
            }
            effects.extend(self.prefetch_stickers());
        }
        effects.extend(self.ask_activity());
        effects.extend(self.connections_changed(view.connections_changed));
        effects
    }
}

impl DiscordAccountHelpers for Application {
    fn prefetch_server_icons(&mut self) -> Option<Effect> {
        let view = self.state.view(Network::Discord)?.clone();
        let prefetched = &mut self.server_icons_prefetched;
        let icons: Vec<String> = view
            .servers
            .iter()
            .filter_map(|server| server.icon.as_ref())
            .filter_map(|url| {
                if url.is_empty() || prefetched.contains(url) {
                    return None;
                }
                prefetched.insert(url.clone());
                let kept = with_network(Network::Discord, |network| network.picture_is_kept(url));
                (kept != Some(true)).then(|| url.clone())
            })
            .collect();
        (!icons.is_empty()).then_some(Effect::Backend(Command::Media(
            MediaCommand::PrefetchPictures(icons),
        )))
    }
}
