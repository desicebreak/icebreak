//! The window's state: the client, what the window keeps of its own (the
//! fields being typed in, the look) and the pump that brings the backend's
//! events. Rune calls [`Window::poll`] at the start of each frame it draws
//! and after every handler, which is where the backend's events and the
//! composer's text meet the core.

use crate::away::WindowAway;
use crate::background::WindowBackground;
use crate::desktop::WindowDesktop;
use crate::memory::WindowMemory;
use crate::reminders::WindowReminders;
use crate::window::control::WindowControl;
use icebreak_rune_calls::call_video::WindowCallVideo;
use icebreak_rune_calls::playback::WindowPlayback;
use icebreak_rune_composer::composer_tools::WindowComposerTools;
use icebreak_rune_composer::forward::WindowForward;
use icebreak_rune_composer::picker::WindowPicker;
use icebreak_rune_kit::theme_art::WindowThemeArt;
use icebreak_rune_kit::threads::WindowThreads;
use icebreak_rune_nav::discover::WindowDiscover;
#[cfg(feature = "plugins")]
use icebreak_rune_nav::plugins::fold::WindowPluginsFold;
use icebreak_rune_nav::switcher::WindowSwitcher;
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
use icebreak_rune_settings::keybinds::WindowKeybinds;
use icebreak_rune_settings::mfa::WindowMfa;
use icebreak_rune_settings::settings::sounds::custom::WindowCustomSounds;
use icebreak_rune_settings::updates::WindowUpdates;
use icebreak_rune_timeline::actions::WindowActions;
use icebreak_rune_timeline::forum::WindowForum;
use icebreak_rune_timeline::interactions::WindowInteractions;
mod control;
pub(crate) mod keys;
mod surfaces;
pub use icebreak_rune_kit::window::Window;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, OverlayAction, PlaceAction, SettingsAction, SignInPhase};
use rune::Tx;

use icebreak_rune_kit::pump::Inbound;

/// When a conversation on its way shows without the pictures that haven't
/// come.
const OPENING_WAKE: rune::WakeKey = rune::WakeKey::new(0x6f70_656e_696e);

/// The window's waker, for [`wake_for_frame`].
static FRAME_WAKER: std::sync::OnceLock<rune::Waker> = std::sync::OnceLock::new();

/// Draws the window for a video's next picture, a worker's or a camera's:
/// they are made off its thread, and nothing else would.
fn wake_for_frame() {
    if let Some(waker) = FRAME_WAKER.get() {
        waker();
    }
}

pub(crate) trait WindowWindow {
    fn setup(&mut self, waker: rune::Waker);
    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool;
    /// Takes one of the pump's arrivals into the window.
    fn take_inbound(&mut self, inbound: Inbound, tx: &mut Tx);
}

impl WindowWindow for Window {
    fn setup(&mut self, waker: rune::Waker) {
        icebreak_rune_kit::code::set_waker(waker.clone());
        // Nothing else draws the window for a video's next picture, a
        // worker's or a camera's.
        let _ = FRAME_WAKER.set(waker.clone());
        icebreak_model::picture::set_frame_wake(wake_for_frame);
        self.pump.set_waker(waker);
        self.pump.watch_control(self.client.runtime());
        self.start_desktop();
        // Before the first backend is followed, which calls its quiet hook.
        self.start_background();
        self.watch_keybinds();
        self.rail_pictures();
        self.follow();
    }

    fn take_inbound(&mut self, inbound: Inbound, tx: &mut Tx) {
        match inbound {
            Inbound::Events(events) => {
                for event in events {
                    // A save with no path is handed over first.
                    if let Some(event) = self.saved_event(event) {
                        self.client.apply(event);
                    }
                }
            }
            // `Pump::next` hands its state on as `Events`.
            Inbound::Voice(_) => {}
            Inbound::Stopped => self.client.stopped(),
            Inbound::Picked(kind, path) => {
                self.client
                    .dispatch(Action::Settings(SettingsAction::PickServerPicture {
                        kind,
                        path,
                    }));
            }
            Inbound::ProfilePicked(kind, path) => {
                self.client
                    .dispatch(Action::Place(PlaceAction::PickProfilePicture {
                        kind,
                        path,
                    }));
            }
            Inbound::PickedIcon(target, path) => {
                self.client.dispatch(match target {
                    icebreak_rune_kit::pump::DialogIcon::NewServer => {
                        Action::Place(PlaceAction::CreateServerIcon(Some(path)))
                    }
                    icebreak_rune_kit::pump::DialogIcon::Group => {
                        Action::Place(PlaceAction::GroupEditIcon(Some(path)))
                    }
                });
            }
            Inbound::PickedSound(path) => {
                self.client
                    .dispatch(Action::Settings(SettingsAction::Soundboard(
                        icebreak_app_state::SoundInput::PickFile(path),
                    )));
            }
            Inbound::CustomSound(slot, result) => {
                self.custom_sound_ready(slot, result);
            }
            Inbound::Fonts(load, files) => self.fonts_loaded(load, files, tx),
            Inbound::Attached(place, paths) => self.stage_picked(place, paths),
            Inbound::Shared(seq, files, cut) => self.shared_copied(seq, files, cut),
            Inbound::ModalFiles(index, files) => {
                self.dispatch(Action::Overlay(OverlayAction::AddModalFiles {
                    index,
                    files,
                }));
            }
            Inbound::SettingsFiles(purpose, paths) => {
                icebreak_rune_settings::settings::picked(self, purpose, &paths);
            }
            Inbound::SettingsSaveFailed(purpose, error) => {
                icebreak_rune_settings::settings::save_failed(self, purpose, &error);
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
                    .dispatch(Action::Overlay(OverlayAction::SetCommandOption {
                        index,
                        value,
                    }));
            }
            Inbound::Devices(result) => {
                self.client.app.preview_devices(result);
            }
            Inbound::Spoken(id, result) => self.client.speech_ended(id, result),
            Inbound::Heard(heard) => self.heard(heard),
            Inbound::Keybind(count, told) => self.keybind_told(count, told),
            Inbound::Control(command) => self.run_control(&command, tx),
            #[cfg(feature = "plugins")]
            Inbound::PluginEvents(events) => {
                for event in events {
                    self.client.apply(event);
                }
            }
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

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        self.ask_notifications();
        while let Some(inbound) = self.pump.next() {
            changed = true;
            self.take_inbound(inbound, tx);
        }
        let layout = self.mobile.layout();
        self.client.app.view_height = layout.height;
        self.client.app.draws_beside = (!self.compact() && self.roster.shows(layout.width))
            .then_some(icebreak_rune_people::ahead::pictures);
        if let Some(left) = self.client.show_opening() {
            tx.wake_at_key(OPENING_WAKE, now + left.as_secs_f64());
        }
        let mut settles = false;
        let of = &self.client.state().navigation;
        if self.sidebar_of != *of {
            // So does another sidebar, while the conversation is on its way.
            self.sidebar_of = of.clone();
            tx.settle_keep_scroll();
            settles = true;
        }
        let place = self.composer_selection;
        changed |= self.sync_composer();
        if self.composer_selection != place {
            // Another conversation takes the place of the last at once:
            // rows of the two don't fade into each other.
            tx.settle();
            settles = true;
        }
        self.sync_editor();
        self.sync_forward();
        self.sync_switcher();
        self.sync_threads();
        self.sync_forum();
        self.sync_composer_tools();
        self.sync_uploads();
        self.sync_picker();
        self.sync_picker_ahead(now);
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
        // Before the desktop, which shows what it asks to be told.
        changed |= self.sync_reminders(now, tx);
        self.sync_desktop();
        self.sync_plugins(tx);
        self.run_dialogs(tx);
        changed |= crate::area::sync(self, tx);
        changed |= self.mobile_sync();
        changed |= self.swipe_sync(now, tx);
        changed |= self.pull_sync(now, tx);
        self.felt_sync(tx);
        for url in self.client.take_open_urls() {
            if self.around.desktop().show_page(&url) {
                continue;
            }
            if let Err(error) = tx.open_url(&url) {
                tracing::warn!(%error, "could not open the page in the browser");
            }
        }
        changed |= self.sync_updates(now, tx);
        self.poll_away(now, tx);
        self.tell_in_use();
        self.sync_background();
        changed |= self.sync_prefs(tx);
        #[cfg(feature = "plugins")]
        self.sync_folds();
        changed |= self.sync_look();
        changed |= self.sync_art();
        self.sync_backdrop(tx);
        self.sync_system_bars(tx);
        changed |= icebreak_rune_kit::pictures::tick(now, tx);
        changed |= icebreak_rune_kit::code::poll();
        self.follow();
        let state = self.client.state();
        let address = state
            .accounts
            .iter()
            .find_map(|account| match &account.sign_in {
                Some(SignInPhase::Code(address)) => Some(address.as_str()),
                _ => None,
            });
        self.qr.follow(address);
        self.roster.follow(state);
        self.friends.sync(state);
        let first = self.lists.first_direct().cloned();
        if self.lists.follow(self.client.state()) {
            let now = self.lists.first_direct();
            if !settles && now.map(|room| &room.id) != first.as_ref().map(|room| &room.id) {
                icebreak_rune_nav::channels::direct::came_first(tx);
            }
            self.rail_pictures();
            self.rooms_in_view();
        }
        if settles {
            self.surfaces = surfaces::standing(self);
        } else {
            surfaces::follow(self, tx);
        }
        icebreak_rune_composer::picker::meter::frame(self, tx);
        changed
    }
}
