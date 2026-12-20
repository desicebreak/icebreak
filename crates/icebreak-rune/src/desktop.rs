//! The desktop around the window (`icebreak_core::desktop`, which the root
//! crate's `src/desktop.rs` fills in): the tray and its menu, closing into
//! it, notifications and what a click on one opens, a later start of
//! Icebreak handing over its link, the tray's Check for updates and
//! Restart, the unread count on a Linux launcher,
//! Icebreak's sounds and copied pictures. Without the root crate, as in the
//! tests, the desktop is `Nothing`, and each does nothing.

use std::sync::Arc;

use icebreak_core::{
    application::Action,
    chat::Alert,
    desktop::{ABOUT, Desktop, Heard, IconChoice, IconTarget, Nothing, Notifier, Tray, TrayChoice},
    sounds::{self, Sound},
    voice,
};
use rune::{AppHandle, CloseResponse, Tx};

#[cfg(desktop)]
mod release;
mod scheme;

#[cfg(desktop)]
pub use release::release_discord_links;

use crate::{activation::Token, view::settings::Section, window::Window};

pub struct Around {
    desktop: Arc<dyn Desktop>,
    /// What waits for the microphone's permission.
    pub(crate) permissions: crate::permissions::Waiting,
    /// Opens, brings forward and closes the window from any thread; none
    /// in the tests, which have no window.
    handle: Option<AppHandle<Window>>,
    tray: Option<Box<dyn Tray>>,
    notifier: Option<Box<dyn Notifier>>,
    /// The activation token of the tray or notification click that opens the
    /// window, for Wayland to bring it forward.
    token: Arc<Token>,
    started: bool,
    /// This start goes to the tray (`--background`), where there is one.
    background: bool,
    /// The window is open, rather than closed into the tray.
    pub shown: bool,
    /// The window has the system's focus.
    pub focused: bool,
    /// Icebreak's sounds play; not in the tests.
    sounds: bool,
    /// What the tray last showed (unread, in a call), and the launcher's
    /// count with the room list's revision it was counted at, so a frame
    /// changing neither tells neither.
    tray_shown: Option<(bool, bool)>,
    taskbar: Option<(u64, u32)>,
    /// What the desktop asks of the look, as the view last read it.
    system: crate::appearance::System,
    /// Whether the window is transparent and what the desktop draws behind
    /// it, as last asked (`see_through`).
    pub(crate) backdrop: (bool, rune::WindowBackdrop),
    /// The native window's handle, as Rune last made it (`native`).
    pub(crate) window: Option<rune::WindowHandle>,
    /// Decoded custom sound files loaded from `<root>/custom-sounds/`.
    pub(crate) custom_sounds: crate::custom_sounds::CustomSounds,
    /// Last error when decoding or saving a custom sound file.
    pub(crate) custom_sound_error: Option<String>,
    /// A Discord link handed over, until Discord is online to open it.
    pending_link: Option<String>,
    /// Whether Discord's links open here, as the system last said.
    discord_links: scheme::DiscordLinks,
}

impl Default for Around {
    fn default() -> Self {
        Self {
            desktop: Arc::new(Nothing),
            permissions: Default::default(),
            handle: None,
            tray: None,
            notifier: None,
            token: Arc::default(),
            started: false,
            background: false,
            shown: true,
            focused: false,
            sounds: false,
            tray_shown: None,
            taskbar: None,
            system: Default::default(),
            backdrop: (false, rune::WindowBackdrop::None),
            window: None,
            custom_sounds: Default::default(),
            custom_sound_error: None,
            pending_link: None,
            discord_links: Default::default(),
        }
    }
}

impl Around {
    /// The desktop for a start of the window, and the link it was started
    /// with.
    pub fn new(
        desktop: Arc<dyn Desktop>,
        handle: AppHandle<Window>,
        link: Option<String>,
        background: bool,
    ) -> Self {
        Self {
            desktop,
            handle: Some(handle),
            background,
            shown: !background,
            sounds: true,
            pending_link: link,
            ..Self::default()
        }
    }

    /// The desktop alone, without a window to open: the tests'.
    #[cfg(test)]
    pub fn for_tests(desktop: Arc<dyn Desktop>) -> Self {
        Self {
            desktop,
            ..Self::default()
        }
    }

    pub fn desktop(&self) -> &dyn Desktop {
        self.desktop.as_ref()
    }

    /// The desktop, to hand to a thread.
    pub(crate) fn shared(&self) -> &Arc<dyn Desktop> {
        &self.desktop
    }

    /// True when running with a real OS window (false in headless unit tests).
    pub fn has_window(&self) -> bool {
        self.handle.is_some()
    }

    /// Whether the desktop asks for less motion.
    pub fn reduced_motion(&self) -> bool {
        self.system.reduced_motion()
    }

    /// Whether the desktop can blur what's behind the window.
    pub fn blur_supported(&self) -> bool {
        self.system.blur_supported()
    }

    /// Notes what the desktop asks of the look, as the view runs.
    pub fn observe<State>(&self, cx: &rune::Cx<State>) {
        self.system.observe(cx);
    }

    /// A notification of Icebreak's own, as an update's: no sound, and
    /// whatever has the focus.
    pub(crate) fn notify(&self, alert: Alert) {
        if let Some(notifier) = &self.notifier {
            notifier.show(alert, true);
        }
    }

    /// Ends Icebreak: the icon goes first, rather than when the desktop
    /// next looks at it.
    pub(crate) fn quit(&mut self) {
        self.tray = None;
        if let Some(handle) = &self.handle {
            handle.quit();
        }
    }

    /// A later start of Icebreak, or the system, handing over a link and
    /// asking for the window: the link opens once Discord is online. Not
    /// before the desktop started, which the first start's own link and
    /// window are.
    pub(crate) fn hand_over(&mut self, link: Option<String>, show: bool) {
        if let Some(link) = link {
            self.pending_link = Some(link);
        }
        if show && self.started {
            self.open_window();
        }
    }

    pub(crate) fn open_window(&mut self) {
        self.shown = true;
        if let Some(handle) = &self.handle {
            handle.open();
        }
    }

    pub(crate) fn close_window(&mut self) {
        self.shown = false;
        self.focused = false;
        if let Some(handle) = &self.handle {
            handle.close();
        }
    }

    /// The tray's artwork, as Settings chose it.
    pub(crate) fn set_tray_icon(
        &self,
        root: &std::path::Path,
        source: IconTarget,
        choice: &IconChoice,
    ) {
        if let Some(tray) = &self.tray {
            tray.set_icon(root, source, choice);
        }
    }

    /// A tray shows the icon now, so the window can close into it.
    pub(crate) fn tray_available(&self) -> bool {
        self.tray.as_ref().is_some_and(|tray| tray.available())
    }
}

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
            crate::updates::exit_for(crate::updates::Exit::Restart);
            handle.quit();
        }
        Heard::Tray(TrayChoice::Quit) => handle.quit(),
        _ => {}
    }
}

impl Window {
    /// Starts the tray, notifications and listening for later starts, once
    /// Rune has given the waker; again for a window opened from the tray,
    /// which does nothing.
    pub(crate) fn start_desktop(&mut self) {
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
        self.around.custom_sounds = crate::custom_sounds::load(self.client.root());
        crate::view::settings::apply_rings(self);
        desktop.start(tell.clone());
        crate::legacy::retarget_defaults(&format!("{}.desktop", desktop.app_id()));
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
            self.around.notifier = Some(crate::notify::start(tell, token));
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
            } else if let Some(handle) = &self.around.handle {
                tracing::info!("no tray available for background start; opening the window");
                self.around.shown = true;
                handle.open();
            }
        }
    }

    /// What the desktop heard, once the window woke for it.
    pub(crate) fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Tray(TrayChoice::Disconnect) => {
                self.dispatch(Action::Voice(voice::Command::Leave));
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
            Heard::Opened(room) => {
                self.settings.open = false;
                self.dispatch(Action::OpenChat(room));
            }
            Heard::Launched { link, .. } => {
                tracing::info!("Icebreak started again; showing the window");
                if let Some(link) = link {
                    self.around.pending_link = Some(link);
                }
            }
            Heard::Updates => self.updates_heard(),
            Heard::Microphone(_) => self.microphone_answered(),
        }
    }

    /// After the core's state changed: what it asked of the desktop, the
    /// tray's dot and the taskbar's unread badge, and a handed-over link once
    /// it can open.
    pub(crate) fn sync_desktop(&mut self) {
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
        }
        if let Some(tray) = &self.around.tray {
            let shown = (
                self.desktop_unread(1) > 0,
                self.client.state().voice.active(),
            );
            if self.around.tray_shown != Some(shown) {
                self.around.tray_shown = Some(shown);
                tray.show(shown.0, shown.1);
            }
        }
        self.sync_taskbar();
        self.open_pending_link();
    }

    /// Unread mentions and direct messages, up to `limit`, as the tray's
    /// dot and the taskbar's badge say them.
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

    /// Updates the OS taskbar/dock unread badge via `rune::taskbar` (Linux,
    /// macOS, and Windows). Skipped in headless unit tests where no window exists.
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
        if told != Some(count) && self.around.has_window() {
            let badge = (count > 0).then_some(count);
            if let Err(error) = crate::shell::set_app_badge(badge) {
                tracing::debug!(%error, "could not update taskbar unread badge");
            }
        }
    }

    /// A link a later start handed over, once Discord is online and no
    /// dialog is in the way. One the core can't open goes to the browser,
    /// after asking, as a clicked one would.
    fn open_pending_link(&mut self) {
        let state = self.client.state();
        if self.around.pending_link.is_none() || !state.discord_online || state.dialog_open() {
            return;
        }
        let Some(link) = self.around.pending_link.take() else {
            return;
        };
        // A click on a notification that started Icebreak, or reached it as a
        // link, opens what a click on it does.
        if let Some(room) = crate::notify::room_of_link(&link) {
            self.heard(Heard::Opened(room));
            return;
        }
        match crate::links::discord_action(self.client.state(), &link) {
            Some(action) => self.dispatch(action),
            None => tracing::warn!("a later start handed Icebreak a link it can't open"),
        }
    }

    /// A new message the core says to tell of: it sounds unless it's in the
    /// conversation in front (a call rings instead), and while Icebreak
    /// isn't in front a notification shows, as the settings allow.
    pub(crate) fn alert(&self, alert: Alert) {
        let focused = self.around.focused;
        let reading = focused && self.client.state().selected.as_ref() == Some(&alert.room);
        if !alert.call && !reading && !alert.quiet {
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
            && let Some(notifier) = &self.around.notifier
        {
            notifier.show(alert, self.prefs.notification_text);
        }
    }

    /// One of Icebreak's sounds at `share` of its loudness, as Settings →
    /// Sounds has it; none while deafened in a call, but deafening's own,
    /// or while streamer mode silences sounds.
    pub(crate) fn play(&self, sound: Sound, share: f32) {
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
            if prefs.custom_choice(slot) == crate::custom_sounds::Choice::File
                && let Some(samples) = self.around.custom_sounds.get(&slot)
            {
                sounds::play_decoded(samples.clone(), gain, voice.speaker.as_deref());
                return;
            }
        }
        sounds::play(prefs.sound_set, sound, gain, voice.speaker.as_deref());
    }

    /// Stores a newly decoded custom sound file or displays its decode/save error.
    pub(crate) fn custom_sound_ready(
        &mut self,
        slot: icebreak_themes::themes::media::SoundSlot,
        result: Result<Arc<[i16]>, String>,
    ) {
        match result {
            Ok(samples) => {
                self.around.custom_sound_error = None;
                self.around.custom_sounds.insert(slot, samples);
                self.prefs
                    .set_custom_sound_choice(slot, crate::custom_sounds::Choice::File);
                crate::view::settings::apply_rings(self);
            }
            Err(error) => {
                self.around.custom_sound_error = Some(error);
            }
        }
    }

    /// Removes a custom sound file and reverts its slot to the default sound.
    pub(crate) fn remove_custom_sound(&mut self, slot: icebreak_themes::themes::media::SoundSlot) {
        if let Err(error) = crate::custom_sounds::remove(self.client.root(), slot) {
            self.around.custom_sound_error = Some(icebreak_core::i18n::fill(
                icebreak_core::i18n::tr("Couldn't remove the sound. {}"),
                &[&error.to_string()],
            ));
            return;
        }
        self.around.custom_sound_error = None;
        self.around.custom_sounds.remove(&slot);
        self.prefs
            .set_custom_sound_choice(slot, crate::custom_sounds::Choice::Default);
        crate::view::settings::apply_rings(self);
    }

    /// Rune's `on_focus`: the core counts what's read and notifies by it.
    pub fn on_focus(&mut self, focused: bool, tx: &mut Tx) {
        self.around.focused = focused;
        self.sync_images(tx);
        if focused {
            self.stop_flashing();
        }
        if !focused {
            self.keys_lost();
        }
        self.client.dispatch(Action::WindowFocused(focused));
    }

    /// Rune's `on_close_request`: the window closes into the tray where
    /// one shows the icon and the setting allows, dropping what it drew;
    /// otherwise Icebreak quits.
    pub fn on_close_request(&mut self, tx: &mut Tx) -> CloseResponse {
        self.keep_placement();
        if self.prefs.close_to_tray && self.around.tray_available() {
            tracing::info!("closing into the tray");
            self.around.shown = false;
            self.around.focused = false;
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
