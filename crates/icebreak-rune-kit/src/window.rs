//! The window's state: the client, what the window keeps of its own (the
//! fields being typed in, the look) and the pump that brings the backend's
//! events. Rune calls [`Window::poll`] at the start of each frame it draws
//! and after every handler, which is where the backend's events and the
//! composer's text meet the core.

use std::sync::Weak;

use icebreak_app_state::{Action, ProfileView};
use icebreak_protocol::chat::RelationshipChange;
use rune::TextEdit;

use crate::{
    call_watch::CallWatch, client::Client, lists::Lists, look::Look, prefs::Prefs, pump::Pump, qr,
};

pub struct Window {
    pub client: Client,
    pub prefs: Prefs,
    /// This start draws on the GPU; Advanced's setting applies from the next.
    pub gpu: bool,
    pub look: Look,
    /// What the applied theme package draws on the window's surfaces
    pub art: crate::ui::theme_art::Held,
    pub pump: Pump,
    /// File dialogs asked for, and the clipboard read a paste asks for.
    pub dialogs: crate::dialogs::Dialogs,
    /// What another app shared, waiting for a conversation (`incoming`).
    pub incoming: crate::incoming::Incoming,
    /// What is on its way to the share sheet or a composer (`outgoing`).
    pub outgoing: crate::outgoing::Outgoing,
    /// The tray, notifications and the rest of the desktop around the window.
    pub around: crate::ui::desktop::Around,
    /// Push to talk's key and the Keybinds page's, as the desktop watches them.
    pub keybinds: crate::ui::keybinds::Keybinds,
    /// Looking for updates, and the build About shows.
    pub updates: crate::ui::updates::UpdatesUi,
    /// What Settings chose that was last told to Rune and the desktop (`apply.rs`).
    pub applied: crate::apply::Applied,
    /// Away detection via `rune::power::system_idle_time()`.
    pub away: crate::ui::away::Away,
    /// For Later's reminder timer.
    pub reminders: crate::ui::reminders::Reminders,
    /// Plugin dialogs, toasts, and widget state.
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "only plugins read it")
    )]
    pub plugins_ui: crate::ui::plugins::PluginsUi,
    /// The open room's composer, and which selection its text belongs to,
    /// so moving to another room shows that room's draft rather than
    /// carrying this one's text over (`AppState::selection_version`).
    pub composer: TextEdit,
    pub composer_selection: u64,
    /// Whose list the sidebar drew last: a server's channels, or the DMs.
    pub sidebar_of: icebreak_app_state::Navigation,
    /// Which dialogs, cards and panels stood over the conversation last, a
    /// bit each: one that comes or goes with a reply moves as it does with
    /// a press.
    pub surfaces: u64,
    /// What the composer last told the core, so a frame with no typing
    /// sends nothing.
    pub told_draft: String,
    /// The code to scan while a sign-in shows one.
    pub qr: qr::Code,
    /// What the rail and the sidebar list.
    pub lists: Lists,
    pub roster: crate::ui::members::Roster,
    pub friends: crate::ui::friends::FriendsState,
    pub account_ui: crate::ui::account::AccountUi,
    pub switcher: crate::ui::switcher::SwitcherUi,
    pub settings: crate::ui::settings::SettingsUi,
    pub threads_ui: crate::ui::threads::ThreadsUi,
    pub forum_ui: crate::ui::forum::ForumUi,
    pub composer_tools: crate::ui::composer_tools::ComposerToolsUi,
    pub servers_ui: crate::ui::servers::ServersUi,
    pub discover_ui: crate::ui::discover::DiscoverUi,
    pub interactions_ui: crate::ui::interactions::InteractionsUi,
    pub inbox_ui: crate::ui::inbox::InboxUi,
    pub mfa_ui: crate::ui::mfa::MfaUi,
    pub server_settings_ui: crate::ui::server_settings::ServerSettingsUi,
    pub channel_settings_ui: crate::ui::channel_settings::ChannelSettingsUi,
    pub person_text: crate::ui::person_dialog::PersonText,
    pub uploads: crate::uploads::UploadsUi,
    pub picker: crate::ui::picker::PickerUi,
    pub playback: crate::ui::playback::PlaybackUi,
    pub call_video: crate::ui::call_video::CallVideoUi,
    pub member_menu: Option<String>,
    pub profile_note: TextEdit,
    pub profile_note_user: Option<String>,
    pub profile_note_saved: String,
    pub profile_confirm: Option<(String, RelationshipChange)>,
    /// The profile opened and the one beside a DM, as last asked for.
    pub profile_pictures: [Weak<ProfileView>; 2],
    /// The account's own profile whose pictures were asked for.
    pub own_pictures: Weak<icebreak_model::chat::Profile>,
    /// The link whose question shows (`link_tip::leaving`), as the link says
    /// it, so the question can warn about its text.
    pub leaving: Option<String>,
    pub menu: Option<String>,
    pub editing: Option<String>,
    pub editor: TextEdit,
    pub search_input: TextEdit,
    pub forward_search: TextEdit,
    pub forward_note: TextEdit,
    pub forward_open: bool,
    pub told_forward_query: String,
    /// Text and attachment spoilers uncovered in the open conversation.
    pub revealed: std::collections::HashSet<String>,
    /// The areas ported from the iced client, each with its own state.
    #[allow(dead_code, reason = "an area keeps state once its port needs it")]
    pub areas: crate::ui::areas::Areas,
    /// The compact layout's page and sheet.
    pub mobile: crate::ui::mobile::Mobile,
}

impl Window {
    pub fn new(client: Client) -> Self {
        let prefs = Prefs::load(client.root());
        Self::with_prefs(client, prefs, true)
    }

    pub fn with_prefs(mut client: Client, prefs: Prefs, gpu: bool) -> Self {
        let applied = crate::apply::Applied::at_start(&prefs);
        let mut look = crate::ui::settings::theme_look(&prefs, client.root());
        look.size = applied.chat();
        for action in prefs.startup_actions() {
            client.dispatch(action);
        }
        let composer = TextEdit::new(client.state().draft());
        let told_draft = composer.text.clone();
        let composer_selection = client.state().selection_version;
        let sidebar_of = client.state().navigation.clone();
        let mut lists = Lists::default();
        lists.restore_dismissed(crate::suggested::dismissed(&prefs));
        lists.follow(client.state());
        Self {
            client,
            prefs,
            gpu,
            look,
            art: Default::default(),
            pump: Pump::default(),
            dialogs: Default::default(),
            incoming: Default::default(),
            outgoing: Default::default(),
            around: Default::default(),
            keybinds: Default::default(),
            updates: Default::default(),
            applied,
            away: Default::default(),
            reminders: Default::default(),
            plugins_ui: Default::default(),
            composer,
            composer_selection,
            sidebar_of,
            surfaces: 0,
            told_draft,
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
            profile_pictures: Default::default(),
            own_pictures: Weak::new(),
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

    pub fn with_desktop(mut self, around: crate::ui::desktop::Around) -> Self {
        self.around = around;
        self
    }

    pub fn send(&mut self) {
        // What's in the composer was for the conversation being left: Enter
        // pressed after choosing another isn't meant for it.
        if self.client.state().opening.is_some() && self.composer.text == self.told_draft {
            return;
        }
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

    pub fn dispatch_now(&mut self, action: Action) {
        let action = self.mobile_joins(action);
        let enters = self.mobile_enters(&action);
        self.feel_action(&action);
        self.client.dispatch(action);
        if enters {
            self.mobile_enter();
        }
        self.follow();
    }

    /// Keeps the composer's text and the draft of the conversation on screen
    /// the same. What's typed after choosing another conversation is for
    /// that one, which shows then, its messages here or not.
    pub fn sync_composer(&mut self) -> bool {
        let has_ahead = self
            .composer
            .text
            .strip_prefix(self.told_draft.as_str())
            .is_some_and(|ahead| !ahead.is_empty());
        if has_ahead && self.client.state().opening.is_some() {
            self.client.dispatch(Action::ShowOpening);
        }
        let selection = self.client.state().selection_version;
        if selection != self.composer_selection {
            let ahead = has_ahead.then(|| self.composer.text[self.told_draft.len()..].to_owned());
            self.composer_selection = selection;
            self.revealed.clear();
            self.leaving = None;
            self.menu = None;
            self.member_menu = None;
            self.composer_tools.tools_open = false;
            self.composer_tools.apps_open = false;
            self.composer_tools.told_mention = None;
            let mut text = self.client.state().draft().to_owned();
            if let Some(ahead) = ahead {
                text.push_str(&ahead);
                self.composer.replace_text(text.clone());
                self.told_draft.clone_from(&text);
                self.client.dispatch(Action::SetDraft(text));
            } else {
                self.told_draft.clone_from(&text);
                self.composer.replace_text(text);
            }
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
            self.told_draft.clear();
            self.told_draft.push_str(draft);
            self.composer.replace_text(draft.to_owned());
            return true;
        }
        false
    }

    pub fn follow(&mut self) {
        if let Some(url) = self.client.take_ask_to_open() {
            self.leaving = Some(url);
        }
        if !self.pump.ready() {
            return;
        }
        let runtime = self.client.runtime().clone();
        if let Some(events) = self.client.take_events() {
            let calls = self.around.desktop().calls();
            let watch = calls
                .zip(self.client.call_ask())
                .map(|(calls, ask)| CallWatch::new(calls, ask));
            self.pump.follow_events(&runtime, events, watch);
        }
        #[cfg(feature = "plugins")]
        if let Some(events) = self.client.take_plugin_events() {
            self.pump.follow_plugins(&runtime, events);
        }
    }
}
