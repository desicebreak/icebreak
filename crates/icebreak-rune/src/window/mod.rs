//! The window's state: the client, what the window keeps of its own (the
//! fields being typed in, the look) and the pump that brings the backend's
//! events. Rune calls [`Window::poll`] at the start of each frame it draws
//! and after every handler, which is where the backend's events and the
//! composer's text meet the core.

use crate::areas::nav::discover::WindowDiscover;
#[cfg(feature = "plugins")]
use crate::areas::nav::plugins::fold::WindowPluginsFold;
use crate::areas::nav::switcher::WindowSwitcher;
use crate::areas::settings::keybinds::WindowKeybinds;
use crate::areas::settings::mfa::WindowMfa;
use crate::areas::settings::settings::sounds::custom::WindowCustomSounds;
use crate::areas::settings::updates::WindowUpdates;
use crate::areas::timeline::actions::WindowActions;
use crate::areas::timeline::forum::WindowForum;
use crate::areas::timeline::interactions::WindowInteractions;
use crate::away::WindowAway;
use crate::desktop::WindowDesktop;
use crate::theme_art::WindowThemeArt;
use crate::window::control::WindowControl;
use icebreak_rune_calls::call_video::WindowCallVideo;
use icebreak_rune_calls::playback::WindowPlayback;
use icebreak_rune_composer::composer_tools::WindowComposerTools;
use icebreak_rune_composer::forward::WindowForward;
use icebreak_rune_composer::picker::WindowPicker;
use icebreak_rune_kit::threads::WindowThreads;
use icebreak_rune_people::person_dialog::WindowPersonDialog;
use icebreak_rune_people::profile::WindowProfile;
use icebreak_rune_plugins_ui::WindowPlugins;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::dress::WindowPluginsLookDress;
use icebreak_rune_server_admin::channel_settings::WindowChannelSettings;
use icebreak_rune_server_admin::server_settings::state::WindowServerSettingsState;
use icebreak_rune_server_admin::servers::WindowServers;
mod control;
pub(crate) mod keys;
pub use icebreak_rune_kit::window::Window;

use icebreak_core::application::prelude::*;
use icebreak_core::application::{Action, DiscordLink};
use rune::{TextEdit, Tx};

use crate::pump::Inbound;

pub(crate) trait WindowWindow {
    fn setup(&mut self, waker: rune::Waker);
    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool;
}

impl WindowWindow for Window {
    fn setup(&mut self, waker: rune::Waker) {
        icebreak_rune_kit::code::set_waker(waker.clone());
        self.pump.set_waker(waker);
        self.pump.watch_control(self.client.runtime());
        self.start_desktop();
        self.watch_keybinds();
        self.rail_pictures();
        self.follow();
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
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
                    crate::areas::settings::settings::picked(self, purpose, &paths);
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
        changed |= crate::area::sync(self, tx);
        changed |= self.mobile_sync();
        for url in self.client.take_open_urls() {
            if let Err(error) = tx.open_url(&url) {
                tracing::warn!(%error, "could not open the page in the browser");
            }
        }
        changed |= self.sync_updates(now, tx);
        self.poll_away(now, tx);
        changed |= self.sync_prefs(tx);
        #[cfg(feature = "plugins")]
        self.sync_folds();
        changed |= self.sync_look();
        changed |= self.sync_art();
        self.sync_backdrop(tx);
        if crate::pictures::has_active() {
            changed |= crate::pictures::tick(now, self.pictures_still(), tx);
        }
        changed |= icebreak_rune_kit::code::poll();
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
}
