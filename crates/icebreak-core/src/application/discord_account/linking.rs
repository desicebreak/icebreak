//! The linked Discord account: linking, switching and forgetting Discord accounts, and the account's absence.

use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::prelude::*;
#[cfg(feature = "discord")]
use icebreak_protocol::backend::Which;

#[doc(hidden)]
pub trait DiscordLinking {
    /// Tells Discord of the person's absence as the window reports it, with
    /// the plugins' say (`presence.idle_options`, with the plugin system):
    /// `stay` keeps the last absence past the window's return until
    /// `presence.wake`, and `after_minutes` sets when idle shows. The plugins
    /// hear `idle_change` as the absence starts or ends.
    fn tell_discord_away(&mut self, since: Option<u64>, show_idle: bool) -> Vec<Effect>;
    /// How linking a Discord account goes, from [`Effect::LinkDiscord`].
    #[cfg(feature = "discord")]
    fn linking(&mut self, progress: icebreak_discord_text::discord_link::Progress) -> Vec<Effect>;
    /// Takes what the connected account says of itself into its row of the
    /// switcher. The list is read when Icebreak starts, before the account
    /// has connected, so a login linked before there could be several has
    /// no name or picture in it until now; the connection's own data fills
    /// them in, and keeps them current when they change.
    #[cfg(feature = "discord")]
    fn describe_active_account(&mut self, username: &str, name: &str, avatar: &str);
    /// Whether linking a Discord account can start: with none linked, or from
    /// Manage Accounts, which adds one to those linked.
    fn can_link_discord(&self) -> bool;
    /// Whether a Discord account with this id is linked on this device.
    fn linked_account(&self, id: &str) -> bool;
    /// Leaves what belonged to the Discord account before after another
    /// became the active one: everything it showed goes, and the new
    /// account's snapshots fill it in again as they come.
    fn switched_discord(&mut self) -> Vec<Effect>;
    /// Forgets the Discord account after it was unlinked.
    fn forget_discord(&mut self) -> Vec<Effect>;
}

impl DiscordLinking for Application {
    fn tell_discord_away(&mut self, since: Option<u64>, show_idle: bool) -> Vec<Effect> {
        #[cfg(feature = "plugins")]
        let (stay, idle_after_ms) = {
            let options = self.plugin_idle_options();
            (
                options.is_some_and(|options| options.stay),
                options
                    .and_then(|options| options.after_minutes)
                    .map(|minutes| u64::from(minutes) * 60_000),
            )
        };
        #[cfg(not(feature = "plugins"))]
        let (stay, idle_after_ms) = (false, None);
        let since = match since {
            None if stay => self.state.away_since,
            since => since,
        };
        let was_away = self.state.away_since.is_some();
        self.state.away_since = since;
        let mut effects = self.feed_quiet_since(since);
        effects.push(Effect::Backend(Command::Account(
            AccountCommand::Inactive {
                since,
                show_idle,
                idle_after_ms,
            },
        )));
        #[cfg(feature = "plugins")]
        if was_away != since.is_some() {
            self.plugins_idle_change(since);
        }
        #[cfg(not(feature = "plugins"))]
        let _ = was_away;
        effects
    }

    #[cfg(feature = "discord")]
    fn linking(&mut self, progress: icebreak_discord_text::discord_link::Progress) -> Vec<Effect> {
        use icebreak_discord_text::discord_link::Progress;
        // Linking that was stopped says nothing more.
        let Some(link) = &mut self.state.discord_mut().link else {
            return vec![];
        };
        match progress {
            Progress::Code(address) => *link = DiscordLink::Code(address),
            Progress::Scanned(name) => *link = DiscordLink::Scanned(name),
            // The browser shows the captcha; the dialog says so and can
            // open it again.
            Progress::Captcha(page) => {
                *link = DiscordLink::Captcha(page.clone());
                return vec![Effect::OpenPage(page)];
            }
            // A code that showed expired, so a new one replaces it. Without
            // one, the service turned Icebreak away.
            Progress::Expired if *link == DiscordLink::Starting => {
                *link = DiscordLink::Failed(
                    "Discord's login service closed the connection. Try again.".into(),
                );
            }
            Progress::Expired => {
                *link = DiscordLink::Starting;
                return vec![Effect::LinkDiscord];
            }
            Progress::NoKeyring => *link = DiscordLink::NoKeyring,
            Progress::Failed(error) => *link = DiscordLink::Failed(error),
            Progress::Linked => {
                self.state.discord_mut().link = None;
                self.state.discord_mut().linked = true;
                // A running Icebreak connects the account; one without Matrix
                // signs in with it.
                return if self.state.primary().signed_in.is_some() {
                    vec![Effect::Backend(Command::Account(AccountCommand::Start))]
                } else {
                    self.start(Which::Saved)
                };
            }
        }
        vec![]
    }

    #[cfg(feature = "discord")]
    fn describe_active_account(&mut self, username: &str, name: &str, avatar: &str) {
        let discord = self.state.discord_mut();
        let Some(row) = discord
            .saved
            .iter_mut()
            .find(|account| account.id == discord.active)
        else {
            return;
        };
        if !username.is_empty() && row.username != username {
            username.clone_into(&mut row.username);
        }
        if !name.is_empty() && row.name != name {
            name.clone_into(&mut row.name);
        }
        if !avatar.is_empty() && row.avatar.as_deref() != Some(avatar) {
            row.avatar = Some(avatar.to_owned());
        }
    }

    fn can_link_discord(&self) -> bool {
        let state = &self.state;
        cfg!(feature = "discord")
            && !state.preview
            && (!state.discord().linked || state.manage_accounts.is_some())
    }

    fn linked_account(&self, id: &str) -> bool {
        self.state
            .discord()
            .saved
            .iter()
            .any(|account| account.id == id)
    }

    fn switched_discord(&mut self) -> Vec<Effect> {
        let active = self.state.discord().active.clone();
        if !active.is_empty() {
            let old = DiscordComposers {
                drafts: self
                    .state
                    .drafts
                    .extract_if(|id, _| Network::of(id) == Network::Discord)
                    .collect(),
                replies: self
                    .state
                    .compose
                    .extract_if(|id, _| Network::of(id) == Network::Discord)
                    .collect(),
                files: self
                    .state
                    .staged
                    .extract_if(|id, _| Network::of(id) == Network::Discord)
                    .collect(),
            };
            self.discord_composers.insert(active, old);
        }
        let state = &mut self.state;
        state.manage_accounts = None;
        // The account now connecting says for itself whether it stops.
        state.discord_mut().stopped = None;
        state.connected_apps = Default::default();
        state.add_friend = None;
        state.status_editor = None;
        state.new_dm = None;
        state.invite = None;
        state.join = None;
        state.discover = None;
        state.create_server = None;
        state.inline_invites.clear();
        state.oauth = None;
        state.scheduled_event = None;
        state.gift = None;
        state.channel_dialog = None;
        state.leave = None;
        state.move_sync = None;
        state.profile_editor = None;
        state.forwarding = None;
        state.add_people = None;
        state.group_edit = None;
        state.switch_voice = None;
        state.reactions = None;
        state.interaction_modal = None;
        state.select_menu = None;
        state.profile = None;
        state.panel_profile = None;
        state.username_saving = false;
        state.username_error = None;
        let discord = state.discord_mut();
        discord.name = None;
        discord.username = None;
        discord.avatar = None;
        discord.decoration = None;
        discord.nameplate = None;
        discord.profile = None;
        discord.presence = None;
        state.pending_watch = None;
        state.pending_camera = None;
        // As in Discord's client, the switch goes Home, to the friends list,
        // with no way back to the account before's places. What was being
        // written in its rooms waits above for that account, so none of it
        // is sent as this one; an edit under way goes.
        if state
            .edit
            .as_ref()
            .is_some_and(|edit| Network::of(&edit.room) == Network::Discord)
        {
            state.edit = None;
        }
        state.nav_back.clear();
        state.nav_forward.clear();
        state.navigation = Navigation::DirectMessages;
        state.dm_screen = Some(DmScreen::Friends);
        let mut effects = self.deselect();
        effects.extend(self.forget_discord());
        self.state.discord_mut().linked = true;
        effects
    }

    fn forget_discord(&mut self) -> Vec<Effect> {
        let dropped = self.drop_voice_recording();
        self.state
            .drafts
            .retain(|id, _| Network::of(id) != Network::Discord);
        self.state
            .compose
            .retain(|id, _| Network::of(id) != Network::Discord);
        self.state
            .staged
            .retain(|id, _| Network::of(id) != Network::Discord);
        if self
            .state
            .sending
            .as_deref()
            .is_some_and(|room| Network::of(room) == Network::Discord)
        {
            self.state.sending = None;
            self.sent_draft = None;
            self.sent_reply = None;
            #[cfg(feature = "plugins")]
            {
                self.pending_send = None;
            }
            self.sent_files.clear();
        }
        self.forwards
            .retain(|sent| Network::of(&sent.forwarding.room) != Network::Discord);
        #[cfg(feature = "discord")]
        {
            self.emoji_prefetched.clear();
            self.emoji_cache_current = false;
        }
        self.state.discord_mut().forget();
        self.state.username_saving = false;
        self.state.username_error = None;
        self.state.call_regions = None;
        self.state.connected_apps = Default::default();
        self.state.recent_mentions = Arc::default();
        self.state.recent_mentions_query = None;
        self.forget_activity_feed();
        self.forget_activity_links();
        self.state.person_dialog = None;
        self.state.server_privacy = None;
        self.state.server_settings = None;
        self.state.channel_settings = None;
        self.state.browse = None;
        self.state.onboarding = None;
        self.pending_onboarding = None;
        self.pending_server = None;
        self.dismissed_onboarding.clear();
        self.state.mfa.clear();
        self.state.people_changed();
        self.state.sound_catalog = None;
        // Its typers' ends would come from the session that's gone, so
        // they go now, as Discord's TypingStore empties when it connects.
        self.state
            .typing_dms
            .retain(|room| Network::of(room) != Network::Discord);
        self.state
            .typing
            .retain(|room, _| Network::of(room) != Network::Discord);
        let mut effects = self.show_lists();
        effects.extend(dropped);
        effects
    }
}
