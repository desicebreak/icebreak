//! State the window keeps between frames for `desktop`, `desktop/scheme`.

use crate::activation::Token;
use crate::window::Window;
use icebreak_protocol::chat::Alert;
use icebreak_protocol::desktop::Desktop;
use icebreak_protocol::desktop::IconChoice;
use icebreak_protocol::desktop::IconTarget;
use icebreak_protocol::desktop::Nothing;
use icebreak_protocol::desktop::Notifier;
use icebreak_protocol::desktop::Tray;
use icebreak_protocol::desktop::background::Background;
use icebreak_protocol::runtime::BackgroundTask;
use rune::AppHandle;
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};

pub struct Around {
    pub desktop: Arc<dyn Desktop>,
    /// What waits for the microphone's permission.
    pub permissions: crate::ui::permissions::Waiting,
    /// Opens, brings forward and closes the window from any thread; none
    /// in the tests, which have no window.
    pub handle: Option<AppHandle<Window>>,
    pub tray: Option<Box<dyn Tray>>,
    pub notifier: Option<Box<dyn Notifier>>,
    /// Reads messages aloud; made at the first one asked.
    pub speaker: Option<icebreak_audio::speech::Speaker>,
    /// The activation token of the tray or notification click that opens the
    /// window, for Wayland to bring it forward.
    pub token: Arc<Token>,
    pub started: bool,
    /// This start goes to the tray (`--background`), where there is one.
    pub background: bool,
    /// The window is open, rather than closed into the tray.
    pub shown: bool,
    /// The window has the system's focus.
    pub focused: bool,
    /// Icebreak's sounds play; not in the tests.
    pub sounds: bool,
    /// What the tray last showed (unread, in a call), and the launcher's
    /// count with the room list's revision it was counted at, so a frame
    /// changing neither tells neither.
    pub tray_shown: Option<(bool, bool)>,
    pub taskbar: Option<(u64, u32)>,
    /// What the desktop asks of the look, as the view last read it.
    pub system: crate::appearance::System,
    /// Whether the window is transparent and what the desktop draws behind
    /// it, as last asked (`see_through`).
    pub backdrop: (bool, rune::WindowBackdrop),
    /// The native window's handle, as Rune last made it (`native`).
    pub window: Option<rune::WindowHandle>,
    /// Decoded custom sound files loaded from `<root>/custom-sounds/`.
    pub custom_sounds: crate::custom_sounds::CustomSounds,
    /// Last error when decoding or saving a custom sound file.
    pub custom_sound_error: Option<String>,
    /// A Discord link handed over, until Discord is online to open it.
    pub pending_link: Option<String>,
    /// Whether Discord's links open here, as the system last said.
    pub discord_links: DiscordLinks,
    /// A phone's running in the background.
    pub phone: Backgrounding,
}

/// A phone's running in the background, as the window last saw it.
#[derive(Default)]
pub struct Backgrounding {
    /// The phone's side of it; none on a computer.
    pub system: Option<Arc<dyn Background>>,
    /// The window doesn't show.
    pub hidden: Arc<AtomicBool>,
    /// Whether the phone was last asked to keep the connection; none to ask
    /// again.
    pub told: Option<bool>,
    /// Whether the system lets notifications show, as last asked.
    pub allowed: bool,
    /// A clicked notification's conversation, until it's listed.
    pub opening: Option<(String, Instant)>,
    /// The conversations with a notification up, and whether each has shown
    /// unread since: one that was, and isn't any more, was read.
    pub talks: Vec<(String, bool)>,
}

impl Default for Around {
    fn default() -> Self {
        Self {
            desktop: Arc::new(Nothing),
            permissions: Default::default(),
            handle: None,
            tray: None,
            notifier: None,
            speaker: None,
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
            phone: Default::default(),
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
    pub fn shared(&self) -> &Arc<dyn Desktop> {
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
    pub fn notify(&self, alert: Alert) {
        if let Some(notifier) = &self.notifier {
            notifier.show(alert, true);
        }
    }

    /// Ends Icebreak: the icon goes first, rather than when the desktop
    /// next looks at it.
    pub fn quit(&mut self) {
        self.tray = None;
        // Stops what is being read before the app goes.
        self.speaker = None;
        if let Some(handle) = &self.handle {
            handle.quit();
        }
    }

    /// A later start of Icebreak, or the system, handing over a link and
    /// asking for the window: the link opens once Discord is online. Not
    /// before the desktop started, which the first start's own link and
    /// window are.
    pub fn hand_over(&mut self, link: Option<String>, show: bool) {
        if let Some(link) = link {
            self.pending_link = Some(link);
        }
        if show && self.started {
            self.open_window();
        }
    }

    pub fn open_window(&mut self) {
        self.shown = true;
        if let Some(handle) = &self.handle {
            handle.open();
        }
    }

    pub fn close_window(&mut self) {
        self.shown = false;
        self.focused = false;
        if let Some(handle) = &self.handle {
            handle.close();
        }
    }

    /// The tray's artwork, as Settings chose it.
    pub fn set_tray_icon(&self, root: &std::path::Path, source: IconTarget, choice: &IconChoice) {
        if let Some(tray) = &self.tray {
            tray.set_icon(root, source, choice);
        }
    }

    /// A tray shows the icon now, so the window can close into it.
    pub fn tray_available(&self) -> bool {
        self.tray.as_ref().is_some_and(|tray| tray.available())
    }
}

/// Whether Discord's links open here, as last read, and the work reading or
/// changing it, which stops with the window.
#[derive(Default)]
pub struct DiscordLinks {
    pub on: Option<bool>,
    pub work: Option<BackgroundTask<()>>,
}

impl DiscordLinks {
    pub fn on(&self) -> Option<bool> {
        self.on
    }
}
