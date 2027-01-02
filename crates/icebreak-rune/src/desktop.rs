//! The desktop around the window (`icebreak_protocol::desktop`, which the root
//! crate's `src/desktop.rs` fills in): the tray and its menu, closing into
//! it, notifications and what a click on one opens, a later start of
//! Icebreak handing over its link, the tray's Check for updates and
//! Restart, the unread count on a Linux launcher,
//! Icebreak's sounds and copied pictures. Without the root crate, as in the
//! tests, the desktop is `Nothing`, and each does nothing.

use crate::area::display::WindowAreaDisplay2;
use crate::background::WindowBackground;
use crate::keybinds_heard::WindowKeybindsHeard;
use icebreak_model::voice::Command;
use icebreak_rune_calls::call_video::WindowCallVideo;
use icebreak_rune_settings::autostart::WindowAutostart;
use icebreak_rune_settings::desktop_scheme::WindowDesktopScheme;
use icebreak_rune_settings::updates::WindowUpdates;
use icebreak_rune_timeline::timeline_place::WindowTimelinePlace;

use std::sync::atomic::Ordering;

use icebreak_app_state::Action;
use icebreak_audio::sounds::{self, Sound};
use icebreak_protocol::{
    chat::Alert,
    desktop::{ABOUT, Heard, TrayChoice},
};
use rune::{AppHandle, CloseResponse, Tx};

#[cfg(desktop)]
mod release;

#[cfg(desktop)]
pub use release::release_discord_links;

use crate::memory::WindowMemory;
use crate::window::Window;
use icebreak_rune_kit::activation::Token;
pub use icebreak_rune_kit::ui::desktop::Around;
use icebreak_rune_settings::settings::Section;

/// What the desktop heard that must happen even while the window is
/// closed, on the thread that heard it: opening, bringing forward or
/// quitting. The rest reaches [`Window::heard`] once the window wakes.
fn first(handle: &AppHandle<Window>, token: &Token, heard: &Heard) {
    // The click that asked for the window may have brought a token for it.
    let activate = || match token.take() {
        Some(token) => handle.activate(token),
        None => handle.open(),
    };
    match heard {
        Heard::Tray(TrayChoice::Open) | Heard::Opened(_) => activate(),
        Heard::Launched { token, .. } => match token {
            Some(token) => handle.activate(token.clone()),
            None => handle.open(),
        },
        // `main` starts Icebreak again once the window ends.
        Heard::Tray(TrayChoice::Restart) => {
            icebreak_rune_settings::updates::exit_for(
                icebreak_rune_settings::updates::Exit::Restart,
            );
            handle.quit();
        }
        Heard::Tray(TrayChoice::Quit) => handle.quit(),
        _ => {}
    }
}

pub(crate) trait WindowDesktop {
    /// Starts the tray, notifications and listening for later starts, once
    /// Rune has given the waker; again for a window opened from the tray,
    /// which does nothing.
    fn start_desktop(&mut self);
    /// What the desktop heard, once the window woke for it.
    fn heard(&mut self, heard: Heard);
    /// After the core's state changed: what it asked of the desktop, the
    /// tray's dot and the taskbar's unread badge, and a handed-over link once
    /// it can open.
    fn sync_desktop(&mut self);
    /// Unread mentions and direct messages, up to `limit`, as the tray's
    /// dot and the taskbar's badge say them.
    fn desktop_unread(&self, limit: u64) -> u64;
    /// Updates the OS taskbar/dock unread badge via `rune::taskbar` (Linux,
    /// macOS, and Windows). Skipped in headless unit tests where no window exists.
    fn sync_taskbar(&mut self);
    /// A link a later start handed over, once Discord is online and no
    /// dialog is in the way. One the core can't open goes to the browser,
    /// after asking, as a clicked one would.
    fn open_pending_link(&mut self);
    /// A new message the core says to tell of: it sounds unless it's in the
    /// conversation in front (a call rings instead), and while Icebreak
    /// isn't in front a notification shows, as the settings allow.
    fn alert(&mut self, alert: Alert);
    /// One of Icebreak's sounds at `share` of its loudness, as Settings →
    /// Sounds has it; none while deafened in a call, but deafening's own,
    /// or while streamer mode silences sounds.
    fn play_sound(&self, sound: Sound, share: f32);
    /// Rune's `on_focus`: the core counts what's read and notifies by it.
    fn on_focus(&mut self, focused: bool, tx: &mut Tx);
    /// Rune's `on_close_request`: the window closes into the tray where
    /// one shows the icon and the setting allows, dropping what it drew;
    /// otherwise Icebreak quits.
    fn on_close_request(&mut self, tx: &mut Tx) -> CloseResponse;
}

impl WindowDesktop for Window {
    fn start_desktop(&mut self) {
        if self.around.started {
            return;
        }
        let handle = self.around.handle.clone();
        let token = self.around.token.clone();
        let Some(tell) = self.pump.tell(move |heard| {
            if let Some(handle) = &handle {
                first(handle, &token, heard);
            }
        }) else {
            return;
        };
        self.around.started = true;
        let desktop = self.around.desktop.clone();
        self.around.custom_sounds = icebreak_rune_kit::custom_sounds::load(self.client.root());
        icebreak_rune_settings::settings::apply_rings(self);
        desktop.start(tell.clone());
        icebreak_rune_settings::legacy::retarget_defaults(&format!("{}.desktop", desktop.app_id()));
        self.read_discord_links();
        self.refresh_autostart();
        let root = self.client.root();
        let (source, choice) = self.prefs.tray_artwork();
        // A real window shows the tray and notifications through Rune; the
        // tests' fake desktop through its own.
        if self.around.has_window() {
            let token = self.around.token.clone();
            self.around.tray = crate::tray::start(
                desktop.clone(),
                tell.clone(),
                root,
                source,
                choice,
                token.clone(),
            );
            self.around.notifier = Some(icebreak_rune_kit::notify::start(tell, token));
        } else {
            self.around.tray = desktop.tray(tell.clone(), root, source, choice);
            self.around.notifier = desktop.notifier(root, tell);
        }
        // With `App::windowless()`, `--background` launches without opening a
        // native window at all. Open the window now if no tray is available to
        // reopen it from (on Windows `tray.available()` is immediate; on Linux
        // the bus replies later and `Heard::Tray(Available)` opens it if lost).
        if self.around.background {
            let in_tray = self
                .around
                .tray
                .as_ref()
                .is_some_and(|tray| !cfg!(windows) || tray.available());
            if in_tray {
                tracing::info!("started windowless in the tray");
                self.around.shown = false;
                self.client.dispatch(Action::WindowFocused(false));
                self.sync_reading();
            } else if let Some(handle) = &self.around.handle {
                tracing::info!("no tray available for background start; opening the window");
                self.around.shown = true;
                handle.open();
            }
        }
    }

    fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Tray(TrayChoice::Disconnect) => {
                self.dispatch(Action::Voice(Command::Leave));
            }
            Heard::Tray(TrayChoice::Available) => {
                // Without a tray to open it from, the window can't stay closed.
                if !self.around.shown
                    && !self.around.tray_available()
                    && let Some(handle) = &self.around.handle
                {
                    tracing::info!("the tray went; opening the window");
                    handle.open();
                }
            }
            // About isn't open to show what the look finds, so a newer
            // release is told of in a notification, as a timed look does.
            Heard::Tray(TrayChoice::CheckForUpdates) => self.look_for_updates(true),
            Heard::Tray(choice) => tracing::debug!(?choice, "the tray asked"),
            Heard::Opened(room) if room == ABOUT => self.open_settings_on(Section::About),
            Heard::Opened(room) => self.open_notified(room),
            Heard::Answered { room, text } => {
                self.dispatch(Action::AnswerNotified { room, text });
            }
            Heard::Read(room) => self.dispatch(Action::MarkRead(room)),
            Heard::Launched { link, .. } => {
                tracing::info!("Icebreak started again; showing the window");
                if let Some(link) = link {
                    self.around.pending_link = Some(link);
                }
            }
            Heard::Updates => self.updates_heard(),
            Heard::Microphone(_) => self.microphone_answered(),
            // The call screen reads them again as it's drawn.
            Heard::CallAudio => {}
            Heard::Pictures(files) => self.pictures_taken(files),
        }
    }

    fn sync_desktop(&mut self) {
        if let Some(asked) = self.client.take_for_desktop() {
            for (sound, share) in asked.sounds {
                self.play(sound, share);
            }
            for alert in asked.alerts {
                self.alert(alert);
            }
            if let Some(bytes) = asked.picture {
                self.copy_picture(bytes);
            }
            if let Some(order) = asked.speech {
                crate::speech::read_aloud(self, order);
            }
        }
        self.sync_talks();
        self.sync_taskbar();
        if let Some(tray) = &self.around.tray {
            let unread = self.around.taskbar.is_some_and(|(_, count)| count > 0);
            let shown = (unread, self.client.state().voice.active());
            if self.around.tray_shown != Some(shown) {
                self.around.tray_shown = Some(shown);
                tray.show(shown.0, shown.1);
            }
        }
        self.open_pending_link();
        self.open_waiting();
    }

    fn desktop_unread(&self, limit: u64) -> u64 {
        let mut total = 0u64;
        for room in &self.client.state().rooms {
            let unread_dm = if room.direct && !room.muted {
                room.unread
            } else {
                0
            };
            total = total.saturating_add(room.mentions.max(unread_dm));
            if total >= limit {
                return limit;
            }
        }
        total
    }

    fn sync_taskbar(&mut self) {
        let revision = self.client.state().list_changes;
        if self
            .around
            .taskbar
            .is_some_and(|(seen, _)| seen == revision)
        {
            return;
        }
        let count = self.desktop_unread(u64::from(u32::MAX)) as u32;
        let told = self.around.taskbar.map(|(_, count)| count);
        self.around.taskbar = Some((revision, count));
        if told != Some(count)
            && let Some(phone) = &self.around.phone.system
        {
            phone.badge(count);
        }
        if told != Some(count) && self.around.has_window() {
            let badge = (count > 0).then_some(count);
            if let Err(error) = crate::shell::set_app_badge(badge) {
                tracing::debug!(%error, "could not update taskbar unread badge");
            }
        }
    }

    fn open_pending_link(&mut self) {
        let state = self.client.state();
        if self.around.pending_link.is_none() || !state.discord().online || state.dialog_open() {
            return;
        }
        let Some(link) = self.around.pending_link.take() else {
            return;
        };
        // A click on a notification that started Icebreak, or reached it as a
        // link, opens what a click on it does.
        if let Some(room) = icebreak_rune_kit::notify::room_of_link(&link) {
            self.heard(Heard::Opened(room));
            return;
        }
        match icebreak_rune_kit::links::link_action(self.client.state(), &link) {
            Some(action) => self.dispatch(action),
            None => tracing::warn!("a later start handed Icebreak a link it can't open"),
        }
    }

    fn alert(&mut self, alert: Alert) {
        let focused = self.around.focused;
        let reading = focused && self.client.state().selected.as_ref() == Some(&alert.room);
        // A phone's notification sounds for itself while Icebreak is hidden.
        let hidden = self.around.phone.hidden.load(Ordering::Acquire);
        if !alert.call && !reading && !alert.quiet && !hidden {
            let share = alert.volume.map_or(1.0, |volume| f32::from(volume) / 100.0);
            let sound = if alert.mention {
                Sound::Mention
            } else {
                Sound::Message
            };
            self.play(sound, share);
        }
        if !alert.call {
            self.flash_taskbar();
        }
        let sharing = self.client.state().voice.sharing.is_some();
        let streamer = self.prefs.streamer.active(sharing);
        if self.prefs.notifications
            && !(streamer && self.prefs.streamer.silence_notifications)
            && !focused
        {
            let mut alert = alert;
            self.phone_alert(&mut alert);
            if self.talk(&alert) {
                return;
            }
            if let Some(notifier) = &self.around.notifier {
                notifier.show(alert, self.prefs.notification_text);
            }
        }
    }

    fn play_sound(&self, sound: Sound, share: f32) {
        let voice = &self.client.state().voice;
        let streamer = self.prefs.streamer.active(voice.sharing.is_some());
        if !self.around.sounds
            || (streamer && self.prefs.streamer.silence_sounds)
            || voice.active() && voice.deafened && !matches!(sound, Sound::Deafen | Sound::Undeafen)
        {
            return;
        }
        let prefs = &self.prefs.sounds;
        let gain = prefs.gain(sound) * share.clamp(0.0, 1.0);
        if prefs.custom_sound_set {
            let slot = icebreak_themes::themes::media::SoundSlot::of_sound(sound);
            if prefs.custom_choice(slot) == icebreak_rune_kit::custom_sounds::Choice::File
                && let Some(samples) = self.around.custom_sounds.get(&slot)
            {
                sounds::play_decoded(samples.clone(), gain, voice.speaker.as_deref());
                return;
            }
        }
        sounds::play(prefs.sound_set, sound, gain, voice.speaker.as_deref());
    }

    fn on_focus(&mut self, focused: bool, tx: &mut Tx) {
        // A phone behind another app decodes no video.
        self.call_video.away = !focused;
        self.apply_video_visibility();
        self.around.focused = focused;
        self.sync_images(tx);
        if focused {
            self.stop_flashing();
        }
        if !focused {
            self.keys_lost();
            icebreak_rune_kit::message_shift::held(self, false);
        }
        self.client.dispatch(Action::WindowFocused(focused));
        self.sync_reading();
        self.background_focus(focused, tx);
        self.tell_in_use();
    }

    fn on_close_request(&mut self, tx: &mut Tx) -> CloseResponse {
        self.keep_placement();
        if self.prefs.close_to_tray && self.around.tray_available() {
            tracing::info!("closing into the tray");
            self.around.shown = false;
            self.around.focused = false;
            self.tell_in_use();
            self.client.dispatch(Action::WindowFocused(false));
            self.client.dispatch(Action::ReleasePreviews);
            self.around.desktop.release_memory();
        } else {
            tracing::info!("window closed without a tray to close to; quitting");
            tx.quit();
        }
        CloseResponse::Close
    }
}
