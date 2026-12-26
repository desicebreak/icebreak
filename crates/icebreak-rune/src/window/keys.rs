//! The window's keys: global shortcuts, the switcher's and the viewer's
//! arrows, and Escape closing the topmost layer.

use crate::area::display::WindowAreaDisplay2;
use crate::keybinds_heard::WindowKeybindsHeard;
use icebreak_app_state::{Action, OverlayAction, PickerAction, PlaceAction, SettingsAction};
use icebreak_rune_calls::playback::WindowPlayback;
use icebreak_rune_composer::app_launcher;
use icebreak_rune_composer::chrome::emoji_suggest::WindowChromeEmojiSuggest;
use icebreak_rune_composer::picker::WindowPicker;
use icebreak_rune_nav::inbox::WindowInbox;
use icebreak_rune_nav::switcher::WindowSwitcher;
use icebreak_rune_people::profile::WindowProfile;
use icebreak_rune_plugins_ui::WindowPlugins;
use icebreak_rune_server_admin::channel_settings::WindowChannelSettings;
use icebreak_rune_server_admin::server_settings::state::WindowServerSettingsState;
use icebreak_rune_settings::settings::WindowSettings;
use icebreak_rune_timeline::message_keys::WindowMessageKeys;
use icebreak_rune_timeline::message_menu::WindowMessageMenu2;
use rune::{BackGestureEvent, Key, KeyEvent, Tx};

use super::Window;
use icebreak_rune_kit::layer::Layer;

/// Whether `event` types `typed`: Rune delivers a Ctrl (Cmd on macOS) chord
/// as `Key::Command(c)`, with the letter lowercased, and only some layouts
/// as the `Key::Text` the key types.
pub(crate) fn chord(event: &KeyEvent, typed: &str) -> bool {
    match &event.key {
        Key::Command(got) => typed.chars().eq(std::iter::once(got.to_ascii_lowercase())),
        Key::Text(got) => got.eq_ignore_ascii_case(typed),
        _ => false,
    }
}

pub(crate) trait WindowKeys {
    /// Global key shortcuts: Ctrl+K (quick switcher), Ctrl+, (settings),
    /// viewer/switcher navigation, Escape dismissing the topmost layer, and
    /// lone modifier keys for keybinds.
    fn on_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool;
    /// Escape closes the topmost layer: a dialog over everything first, then
    /// the overlays, the menus, the composer's states and the side panels.
    fn escape_layers(&mut self) -> bool;
    /// Android's predictive back gesture. Declining it leaves the system to
    /// send Escape (`Key::Escape` through `on_key`), which is the one path Back
    /// takes; having a handler at all is what makes Android hand Back to Rune
    /// rather than leave the app. A focused field would take that Escape and
    /// only let go of the focus, so a press of Back would seem to do nothing:
    /// then the field lets go here and Escape is run past it.
    fn on_back_gesture(&mut self, event: BackGestureEvent, tx: &mut Tx) -> bool;
    /// The dialogs Escape cancels before anything under them.
    fn escape_dialog_action(&self) -> Option<Action>;
    /// The core's modals, topmost first.
    fn escape_modal_action(&self) -> Option<Action>;
    /// The composer's states and the side panels, innermost first.
    fn escape_composer_action(&self) -> Option<Action>;
}

impl WindowKeys for Window {
    fn on_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        self.areas.profile.card.pressed = None;
        if self.modifier_key(event, tx) {
            return true;
        }
        if self.display_key(event, tx) {
            return true;
        }
        let signed_in =
            self.client.state().preview || self.client.state().primary().signed_in.is_some();
        if signed_in && event.mods.alt && !event.mods.primary() {
            match event.key {
                Key::Left => {
                    self.dispatch(Action::NavigateBack);
                    return true;
                }
                Key::Right => {
                    self.dispatch(Action::NavigateForward);
                    return true;
                }
                _ => {}
            }
        }
        if signed_in && event.mods.primary() && !event.mods.alt {
            if chord(event, "k") {
                self.account_ui.open = false;
                self.dispatch(Action::ToggleSwitcher);
                return true;
            }
            if chord(event, ",") {
                self.account_ui.open = false;
                self.toggle_settings();
                return true;
            }
        }
        if self.client.state().viewer.is_some() {
            match event.key {
                Key::Escape => {
                    if self.areas.messages.media.take().is_none() {
                        self.dispatch(Action::CloseImage);
                    }
                    return true;
                }
                Key::Left => {
                    self.dispatch(Action::StepImage(-1));
                    return true;
                }
                Key::Right => {
                    self.dispatch(Action::StepImage(1));
                    return true;
                }
                _ => {}
            }
        }
        if self.client.state().switcher.is_some() {
            match event.key {
                Key::Escape => {
                    self.dispatch(Action::CloseSwitcher);
                    return true;
                }
                Key::Down => {
                    self.step_switcher(1);
                    return true;
                }
                Key::Up => {
                    self.step_switcher(-1);
                    return true;
                }
                Key::Tab => {
                    self.step_switcher(if event.mods.shift { -1 } else { 1 });
                    return true;
                }
                Key::Enter => {
                    self.go_switcher();
                    return true;
                }
                _ => {}
            }
        }
        if self.message_menu_key(event, tx) {
            return true;
        }
        if self.message_keys(event, tx) {
            return true;
        }
        event.key == Key::Escape && self.escape_layers()
    }

    fn on_back_gesture(&mut self, event: BackGestureEvent, tx: &mut Tx) -> bool {
        if !(self.compact() && event == BackGestureEvent::Committed && tx.text_focused()) {
            return false;
        }
        // Rune drops what a declining handler asked of `tx`, so this takes
        // the press only when something closed; else Escape blurs as ever.
        tx.blur();
        let escape = KeyEvent::from(Key::Escape);
        self.emoji_key(&escape, tx) || self.on_key(&escape, tx)
    }

    fn escape_layers(&mut self) -> bool {
        if self.plugin_escape() || self.escape_video_fullscreen() {
            return true;
        }
        // A phone's link question is over everything, so it goes first.
        if self.compact() && self.leaving.take().is_some() {
            return true;
        }
        // What went wrong is over every dialog and page.
        if icebreak_rune_settings::problems::dismiss(self) {
            return true;
        }
        // The "Share to" page is over every other dialog.
        if self.cancel_share() {
            return true;
        }
        if std::mem::take(&mut self.friends.menu_open) {
            return true;
        }
        if self.uploads.refusal.take().is_some() {
            return true;
        }
        if crate::area::escape(self, Layer::Dialog) {
            return true;
        }
        if let Some(action) = self.escape_dialog_action() {
            self.dispatch(action);
            return true;
        }
        if self.escape_server_settings() || self.escape_channel_settings() {
            return true;
        }
        if let Some(action) = self.escape_modal_action() {
            self.dispatch(action);
            return true;
        }
        if self.picker.open {
            self.close_picker();
            return true;
        }
        if self.composer_tools.apps_open {
            app_launcher::close(self);
            return true;
        }
        if crate::area::escape(self, Layer::Overlay) {
            return true;
        }
        if self.settings.open && self.mobile_detail_back() {
            return true;
        }
        if self.settings.open {
            self.settings.open = false;
            return true;
        }
        if self.account_ui.open {
            self.account_ui.open = false;
            return true;
        }
        if self.composer_tools.tools_open {
            self.composer_tools.tools_open = false;
            return true;
        }
        if self.leaving.take().is_some() {
            return true;
        }
        if self.menu.take().is_some() || self.member_menu.take().is_some() {
            return true;
        }
        if crate::area::escape(self, Layer::Menu) {
            return true;
        }
        if let Some(action) = self.escape_composer_action() {
            self.dispatch(action);
            return true;
        }
        if self.inbox_ui.open {
            self.close_inbox();
            return true;
        }
        if self.client.state().profile.is_some() {
            self.save_profile_note();
            self.dispatch(Action::CloseProfile);
            return true;
        }
        if self.client.state().pins.is_some() {
            self.dispatch(Action::ShowPins(false));
            return true;
        }
        if self.client.state().search_shown().is_some() {
            self.dispatch(Action::Place(PlaceAction::Search(String::new())));
            return true;
        }
        self.mobile_escape()
    }

    fn escape_dialog_action(&self) -> Option<Action> {
        let state = self.client.state();
        if !state.mfa.is_empty() {
            Some(Action::Settings(SettingsAction::CancelMfa))
        } else if state.person_dialog.is_some() {
            Some(Action::Settings(SettingsAction::ClosePersonDialog))
        } else {
            None
        }
    }

    fn escape_modal_action(&self) -> Option<Action> {
        let state = self.client.state();
        let action = if state.select_menu.is_some() {
            Action::Overlay(OverlayAction::CloseSelect)
        } else if state.interaction_modal.is_some() {
            Action::Overlay(OverlayAction::CloseModal)
        } else if state.forwarding.is_some() {
            Action::CloseForward
        } else if state.switch_voice.is_some() {
            Action::CancelVoiceSwitch
        } else if state.channel_dialog.is_some() {
            Action::Place(PlaceAction::CloseChannelDialog)
        } else if state.leave.is_some() {
            Action::Place(PlaceAction::CloseLeave)
        } else if state.invite.is_some() {
            Action::Place(PlaceAction::CloseInvite)
        } else if state.join.is_some() {
            Action::Place(PlaceAction::CloseJoin)
        } else if state.create_server.is_some() {
            Action::Place(PlaceAction::CloseCreateServer)
        } else if state.poll_draft.is_some() {
            Action::ClosePollDraft
        } else if state.new_dm.is_some() {
            Action::CloseNewDm
        } else {
            return None;
        };
        Some(action)
    }

    fn escape_composer_action(&self) -> Option<Action> {
        let state = self.client.state();
        let action = if state.command_draft().is_some() || state.slash_query().is_some() {
            Action::Overlay(OverlayAction::CloseCommand(false))
        } else if state.edit().is_some() {
            Action::CancelEdit
        } else if state.compose().is_some() {
            Action::CancelCompose
        } else if state.new_post().is_some() {
            Action::Picker(PickerAction::CloseNewPost)
        } else if state.new_thread().is_some() {
            Action::Picker(PickerAction::CloseNewThread)
        } else if state.aside.is_some() {
            Action::CloseAside
        } else if state.thread_list().is_some() {
            Action::Picker(PickerAction::ShowThreads(false))
        } else {
            return None;
        };
        Some(action)
    }
}
