//! The window's state: the client, what the window keeps of its own (the
//! fields being typed in, the look) and the pump that brings the backend's
//! events. Rune calls [`Window::poll`] at the start of each frame it draws
//! and after every handler, which is where the backend's events and the
//! composer's text meet the core.

pub(crate) mod keys;
pub mod mobile;

use icebreak_core::application::prelude::*;
use std::sync::Weak;

use icebreak_core::{
    application::{Action, DiscordLink, ProfileView},
    chat::RelationshipChange,
};
use rune::{TextEdit, Tx};

use crate::{
    client::Client,
    lists::Lists,
    look::Look,
    prefs::Prefs,
    pump::{Inbound, Pump},
    view::qr,
};

pub struct Window {
    pub client: Client,
    pub prefs: Prefs,
    /// This start draws on the GPU; Advanced's setting applies from the next.
    pub gpu: bool,
    pub look: Look,
    /// What the applied theme package draws on the window's surfaces
    pub(crate) art: crate::theme_art::Held,
    pub(crate) pump: Pump,
    /// File dialogs asked for, and the clipboard read a paste asks for.
    pub(crate) dialogs: crate::dialogs::Dialogs,
    /// The tray, notifications and the rest of the desktop around the window.
    pub(crate) around: crate::desktop::Around,
    /// Push to talk's key and the Keybinds page's, as the desktop watches them.
    pub(crate) keybinds: crate::keybinds::Keybinds,
    /// Looking for updates, and the build About shows.
    pub(crate) updates: crate::updates::UpdatesUi,
    /// What Settings chose that was last told to Rune and the desktop (`apply.rs`).
    pub(crate) applied: crate::apply::Applied,
    /// Away detection via `rune::power::system_idle_time()`.
    pub(crate) away: crate::away::Away,
    /// Plugin dialogs, toasts, and widget state.
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "only plugins read it")
    )]
    pub(crate) plugins_ui: crate::plugins::PluginsUi,
    /// The open room's composer, and which selection its text belongs to,
    /// so moving to another room shows that room's draft rather than
    /// carrying this one's text over (`AppState::selection_version`).
    pub composer: TextEdit,
    composer_selection: u64,
    /// What the composer last told the core, so a frame with no typing
    /// sends nothing.
    told_draft: String,
    /// The Discord token being pasted on the sign-in screen.
    pub token: TextEdit,
    /// The code to scan while linking shows one.
    pub qr: qr::Code,
    /// What the rail and the sidebar list.
    pub lists: Lists,
    pub roster: crate::view::members::Roster,
    pub friends: crate::view::friends::FriendsState,
    pub account_ui: crate::view::account::AccountUi,
    pub switcher: crate::view::switcher::SwitcherUi,
    pub settings: crate::view::settings::SettingsUi,
    pub threads_ui: crate::view::threads::ThreadsUi,
    pub forum_ui: crate::view::forum::ForumUi,
    pub composer_tools: crate::view::composer_tools::ComposerToolsUi,
    pub servers_ui: crate::view::servers::ServersUi,
    pub discover_ui: crate::view::discover::DiscoverUi,
    pub interactions_ui: crate::view::interactions::InteractionsUi,
    pub inbox_ui: crate::view::inbox::InboxUi,
    pub mfa_ui: crate::view::mfa::MfaUi,
    pub server_settings_ui: crate::view::server_settings::ServerSettingsUi,
    pub channel_settings_ui: crate::view::channel_settings::ChannelSettingsUi,
    pub person_text: crate::view::person_dialog::PersonText,
    pub uploads: crate::view::uploads::UploadsUi,
    pub picker: crate::view::picker::PickerUi,
    pub playback: crate::view::playback::PlaybackUi,
    pub call_video: crate::view::call_video::CallVideoUi,
    pub member_menu: Option<String>,
    pub profile_note: TextEdit,
    pub profile_note_user: Option<String>,
    pub profile_note_saved: String,
    pub profile_confirm: Option<(String, RelationshipChange)>,
    pub(crate) profile_pictures: Weak<ProfileView>,
    pub leaving: Option<String>,
    pub menu: Option<String>,
    pub editing: Option<String>,
    pub editor: TextEdit,
    pub search_input: TextEdit,
    pub forward_search: TextEdit,
    pub forward_note: TextEdit,
    pub(crate) forward_open: bool,
    pub(crate) told_forward_query: String,
    /// Text and attachment spoilers uncovered in the open conversation.
    pub revealed: std::collections::HashSet<String>,
    /// The areas ported from the iced client, each with its own state.
    #[allow(dead_code, reason = "an area keeps state once its port needs it")]
    pub areas: crate::area::Areas,
    /// The compact layout's page and sheet.
    pub mobile: mobile::Mobile,
}

impl Window {
    #[cfg(test)]
    pub fn new(client: Client) -> Self {
        let prefs = Prefs::load(client.root());
        Self::with_prefs(client, prefs, true)
    }

    /// The window over `prefs` as `run` loaded them, drawing on the GPU or not.
    pub fn with_prefs(mut client: Client, prefs: Prefs, gpu: bool) -> Self {
        let applied = crate::apply::Applied::at_start(&prefs);
        let mut look = crate::view::settings::theme_look(&prefs, client.root());
        look.size = applied.chat();
        for action in prefs.startup_actions() {
            client.dispatch(action);
        }
        let composer = TextEdit::new(client.state().draft());
        let told_draft = composer.text.clone();
        let composer_selection = client.state().selection_version;
        let mut lists = Lists::default();
        lists.follow(client.state());
        Self {
            client,
            prefs,
            gpu,
            look,
            art: Default::default(),
            pump: Pump::default(),
            dialogs: Default::default(),
            around: Default::default(),
            keybinds: Default::default(),
            updates: Default::default(),
            applied,
            away: Default::default(),
            plugins_ui: Default::default(),
            composer,
            composer_selection,
            told_draft,
            token: TextEdit::new("").secure(),
            qr: qr::Code::default(),
            lists,
            roster: Default::default(),
            friends: Default::default(),
            account_ui: Default::default(),
            switcher: Default::default(),
            settings: Default::default(),
            threads_ui: Default::default(),
            forum_ui: Default::default(),
            composer_tools: Default::default(),
            servers_ui: Default::default(),
            discover_ui: Default::default(),
            interactions_ui: Default::default(),
            inbox_ui: Default::default(),
            mfa_ui: Default::default(),
            server_settings_ui: Default::default(),
            channel_settings_ui: Default::default(),
            person_text: Default::default(),
            uploads: Default::default(),
            picker: Default::default(),
            playback: Default::default(),
            call_video: Default::default(),
            member_menu: None,
            profile_note: TextEdit::new(""),
            profile_note_user: None,
            profile_note_saved: String::new(),
            profile_confirm: None,
            profile_pictures: Weak::new(),
            leaving: None,
            menu: None,
            editing: None,
            editor: TextEdit::new(""),
            search_input: TextEdit::new(""),
            forward_search: TextEdit::new(""),
            forward_note: TextEdit::new(""),
            forward_open: false,
            told_forward_query: String::new(),
            revealed: Default::default(),
            areas: Default::default(),
            mobile: Default::default(),
        }
    }

    /// The window with the desktop around it, for a start of Icebreak.
    pub fn with_desktop(mut self, around: crate::desktop::Around) -> Self {
        self.around = around;
        self
    }

    /// Rune's waker, once: the backend started before the window ran is
    /// followed from here.
    pub fn setup(&mut self, waker: rune::Waker) {
        crate::view::code::set_waker(waker.clone());
        self.pump.set_waker(waker);
        self.pump.watch_control(self.client.runtime());
        self.start_desktop();
        self.watch_keybinds();
        self.rail_pictures();
        self.follow();
    }

    /// Takes in what the backend sent and what was typed; true when the
    /// view has something new to show.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        self.ask_notifications();
        while let Some(inbound) = self.pump.next() {
            changed = true;
            match inbound {
                Inbound::Events(events) => {
                    for event in events {
                        self.client.apply(event);
                    }
                }
                Inbound::Stopped => self.client.stopped(),
                Inbound::Link(step) => self.client.linking(step),
                Inbound::Picked(kind, path) => {
                    self.client
                        .dispatch(Action::PickServerPicture { kind, path });
                }
                Inbound::ProfilePicked(kind, path) => {
                    self.client
                        .dispatch(Action::PickProfilePicture { kind, path });
                }
                Inbound::PickedIcon(target, path) => {
                    self.client.dispatch(match target {
                        crate::pump::DialogIcon::NewServer => Action::CreateServerIcon(Some(path)),
                        crate::pump::DialogIcon::Group => Action::GroupEditIcon(Some(path)),
                    });
                }
                Inbound::PickedSound(path) => {
                    self.client.dispatch(Action::Soundboard(
                        icebreak_core::application::SoundInput::PickFile(path),
                    ));
                }
                Inbound::CustomSound(slot, result) => {
                    self.custom_sound_ready(slot, result);
                }
                Inbound::Fonts(load, files) => self.fonts_loaded(load, files, tx),
                Inbound::Attached(place, paths) => self.stage_picked(place, paths),
                Inbound::ModalFiles(index, files) => {
                    self.dispatch(Action::AddModalFiles { index, files });
                }
                Inbound::SettingsFiles(purpose, paths) => {
                    crate::view::settings::picked(self, purpose, &paths);
                }
                Inbound::CopyPicture(image) => {
                    tx.copy_rich(rune::ClipboardContent::default().with_image(image));
                }
                Inbound::UploadPreview(path, picture) => {
                    self.pump.finish_preview(&path);
                    self.upload_preview(path, picture);
                }
                Inbound::CommandFile { index, value } => {
                    self.client
                        .dispatch(Action::SetCommandOption { index, value });
                }
                Inbound::Devices(result) => {
                    self.client.app.preview_devices(result);
                }
                Inbound::Heard(heard) => self.heard(heard),
                Inbound::Keybind(count, told) => self.keybind_told(count, told),
                Inbound::Control(command) => self.run_control(&command, tx),
                #[cfg(feature = "plugins")]
                Inbound::PluginSaved {
                    plugin,
                    call,
                    saved,
                } => self.plugin_saved(plugin, call, saved),
                #[cfg(feature = "plugins")]
                Inbound::PluginOpened {
                    plugin,
                    call,
                    opened,
                } => self.plugin_opened(plugin, call, opened),
                #[cfg(feature = "plugins")]
                Inbound::PluginFile(path) => self.plugin_file(path),
            }
            self.follow();
        }
        changed |= self.sync_composer();
        self.sync_editor();
        self.sync_forward();
        self.sync_switcher();
        self.sync_threads();
        self.sync_forum();
        self.sync_composer_tools();
        self.sync_uploads();
        self.sync_picker();
        changed |= self.sync_video();
        changed |= self.sync_call_video();
        self.sync_servers();
        self.sync_discover();
        self.sync_interactions();
        self.sync_mfa();
        self.sync_server_settings();
        self.sync_channel_settings();
        self.sync_person_dialog();
        self.sync_profile_note();
        self.profile_pictures();
        self.sync_desktop();
        self.sync_plugins(tx);
        self.run_dialogs(tx);
        changed |= self.areas_sync(tx);
        changed |= self.mobile_sync();
        for url in self.client.take_open_urls() {
            if let Err(error) = tx.open_url(&url) {
                tracing::warn!(%error, "could not open the page in the browser");
            }
        }
        changed |= self.sync_updates(now, tx);
        self.poll_away(now, tx);
        changed |= self.sync_prefs(tx);
        changed |= self.sync_look();
        changed |= self.sync_art();
        self.sync_backdrop(tx);
        if crate::pictures::has_active() {
            changed |= crate::pictures::tick(now, self.pictures_still(), tx);
        }
        changed |= crate::view::code::poll();
        self.follow();
        let state = self.client.state();
        if (state.preview || state.account.is_some() || state.discord_linked)
            && state.manage_accounts.is_none()
            && !self.token.text.is_empty()
        {
            // Drop the editor and its undo history on leaving sign-in.
            self.token = TextEdit::new("").secure();
        }
        let address = match &state.discord_link {
            Some(DiscordLink::Code(address)) => Some(address.as_str()),
            _ => None,
        };
        self.qr.follow(address);
        self.roster.follow(state);
        self.friends.sync(state);
        if self.lists.follow(self.client.state()) {
            self.rail_pictures();
        }
        changed
    }

    /// Sends the composer's text as the room's draft, and sends the
    /// message.
    pub fn send(&mut self) {
        self.sync_composer();
        self.client.dispatch(Action::Send);
        self.composer
            .replace_text(self.client.state().draft().to_owned());
        self.told_draft.clone_from(&self.composer.text);
        self.follow();
    }

    pub fn dispatch(&mut self, action: Action) {
        if let Some(action) = self.gate_microphone(action) {
            self.dispatch_now(action);
        }
    }

    /// [`Window::dispatch`] without waiting for a permission.
    pub(crate) fn dispatch_now(&mut self, action: Action) {
        self.mobile_enter(&action);
        self.client.dispatch(action);
        self.follow();
    }

    /// A new room's draft replaces the composer's text, as does a draft the
    /// core changed itself (a sent message's, once the network took it);
    /// otherwise typed text goes to the core as the draft. True when the
    /// composer changed.
    fn sync_composer(&mut self) -> bool {
        let selection = self.client.state().selection_version;
        if selection != self.composer_selection {
            self.composer_selection = selection;
            self.revealed.clear();
            self.leaving = None;
            self.menu = None;
            self.member_menu = None;
            self.composer_tools.tools_open = false;
            self.composer_tools.told_mention = None;
            self.composer
                .replace_text(self.client.state().draft().to_owned());
            self.told_draft.clone_from(&self.composer.text);
            return true;
        }
        if self.composer.text != self.told_draft {
            self.told_draft.clone_from(&self.composer.text);
            self.client
                .dispatch(Action::SetDraft(self.told_draft.clone()));
            return false;
        }
        let draft = self.client.state().draft();
        if draft != self.told_draft {
            self.composer.replace_text(draft.to_owned());
            self.told_draft.clone_from(&self.composer.text);
            return true;
        }
        false
    }

    /// A backend or a linking started since the last look: the pump
    /// follows it in place of the one before.
    pub(crate) fn follow(&mut self) {
        if let Some(url) = self.client.take_ask_to_open() {
            self.leaving = Some(url);
        }
        if !self.pump.ready() {
            return;
        }
        let runtime = self.client.runtime().clone();
        if let Some(events) = self.client.take_events() {
            self.pump.follow_events(&runtime, events);
        }
        if let Some(progress) = self.client.take_linking() {
            self.pump.follow_linking(&runtime, progress);
        }
        if self.client.state().discord_link.is_none() {
            self.pump.stop_linking();
        }
    }
}
