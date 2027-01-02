//! What the window asks of the desktop beyond Rune: the tray icon's
//! artwork, a later start of Icebreak handing over, starting at sign-in,
//! Discord's links, updates, the window's icon and keybinds in other apps.
//! The root crate's desktop modules do each (`src/desktop.rs`), and tell the
//! window what they hear through a [`Tell`], from threads of their own.
//! Without them, as in the tests, each does nothing ([`Nothing`]).

use std::{path::Path, sync::Arc};

pub mod background;
pub mod calls;

use crate::{
    chat::Alert,
    keybinds::{Action, Status, Watched},
    runtime::BackgroundRuntime,
    share::{ShareSheet, Sharing},
};
/// What the tray's icon or its menu asks for, or says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayChoice {
    Open,
    Disconnect,
    CheckForUpdates,
    Restart,
    Quit,
    /// A tray came or went, which decides what closing the window does.
    Available,
}

/// The two independently configurable desktop icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconTarget {
    Application,
    Tray,
}

/// The artwork a desktop icon uses. Theme IDs name built-in palettes.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IconChoice {
    #[default]
    Default,
    Theme(String),
    Custom,
}

/// What the desktop said, for the window to act on.
#[derive(Clone, Debug)]
pub enum Heard {
    Tray(TrayChoice),
    /// A notification was clicked: its conversation, or [`ABOUT`].
    Opened(String),
    /// A conversation was answered in its notification
    /// ([`background::Background::talk`]).
    Answered {
        room: String,
        text: String,
    },
    /// Its notification's Mark as Read was pressed.
    Read(String),
    /// Icebreak was started again on this folder: the desktop's activation
    /// token for that start, and the link it brought.
    Launched {
        token: Option<String>,
        link: Option<String>,
    },
    /// The look at the releases, or the update, went a step further.
    Updates,
    /// The person answered the microphone's permission prompt, which
    /// [`Desktop::ask_microphone`] showed: whether they allowed it.
    Microphone(bool),
    /// Where the call can be heard changed ([`calls::Calls::routes`]).
    CallAudio,
    /// The files the system's photo picker or camera gave
    /// ([`Desktop::pick_photos`], [`Desktop::take_photo`]), empty when the
    /// person chose none; none when they couldn't be got.
    Pictures(Option<Vec<std::path::PathBuf>>),
}

/// Hands what the desktop heard to the window's event loop.
pub type Tell = Arc<dyn Fn(Heard) + Send + Sync>;

/// The "conversation" of the notification of a newer release: opening it
/// shows About.
pub const ABOUT: &str = "icebreak:about";

/// The tray's icon while it's there.
pub trait Tray {
    /// A tray shows the icon now, so the window can close into it.
    fn available(&self) -> bool;
    /// The unread dot, and Disconnect in its menu during a call.
    fn show(&self, unread: bool, call: bool);
    fn set_icon(&self, _root: &Path, _source: IconTarget, _choice: &IconChoice) {}
}

/// Shows desktop notifications.
pub trait Notifier {
    /// `text` says what the message says, rather than only who wrote.
    fn show(&self, alert: Alert, text: bool);
}

/// What About shows of the releases.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdatesShown {
    pub status: UpdateStatus,
    /// The release offered or skipped.
    pub latest: String,
    pub error: String,
    pub notes: String,
    /// A package manager installed this copy, which updates it.
    pub manager: String,
    pub can_install: bool,
    /// What Update and restart will do, or why this copy can't.
    pub install_note: String,
    pub install_error: String,
    /// Downloading or finishing an update: how far, in words and as a
    /// fraction (below 0 while it can't say), and whether it can stop.
    pub installing: bool,
    pub install_text: String,
    pub install_progress: f32,
    pub can_cancel: bool,
    /// This platform never lets Icebreak replace itself, as on a phone:
    /// About offers no switch for it.
    pub by_hand: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Skipped,
    Failed,
    Source,
}

/// The choices about updates the layout keeps.
#[derive(Clone, Debug, Default)]
pub struct UpdateChoices {
    pub nightlies: bool,
    pub skipped: Option<String>,
}

/// The release the last look found worth telling of: its tag and its page.
#[derive(Clone, Debug)]
pub struct Offered {
    pub tag: String,
    pub page: String,
    /// Skipped by the person: About still links it, but offers nothing.
    pub skipped: bool,
}

/// Looks at the releases and installs one.
pub trait Updates {
    /// Asks GitHub for the releases, unless a look is under way; tells
    /// [`Heard::Updates`] when it's done.
    fn look(&self);
    fn shown(&self, choices: &UpdateChoices) -> UpdatesShown;
    /// An update is downloading or ready, which About shows the progress
    /// of: what [`Updates::shown`] says as `installing`, without working
    /// out the rest.
    fn installing(&self) -> bool;
    /// The newest release the choices let through.
    fn offered(&self, choices: &UpdateChoices) -> Option<Offered>;
    /// Downloads the offered release and checks it; tells [`Heard::Updates`]
    /// as it goes, and once it's [`Updates::ready`].
    fn install(&self, choices: &UpdateChoices);
    fn cancel(&self);
    /// The update is ready for Icebreak to end and finish it.
    fn ready(&self) -> bool;
}

/// How the desktop starts Icebreak at sign-in, as its entry has it: not at
/// all, with the window, or minimized to the tray (`--background`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Autostart {
    Off,
    Window,
    Tray,
}

/// The desktop's parts that don't need the window, which the root crate
/// fills in.
pub trait Desktop: Send + Sync {
    /// The window's app ID on Linux, which names its desktop entry.
    fn app_id(&self) -> &'static str {
        ""
    }
    /// Hands the desktop what it tells the window with: updates' results.
    fn start(&self, _tell: Tell) {}
    /// A tray of this desktop's own, for the tests' fake desktops: the
    /// window shows the tray through Rune's `Tray`, which the root crate
    /// gives only the artwork for ([`Desktop::tray_icons`]), and so none here.
    fn tray(
        &self,
        _tell: Tell,
        _root: &Path,
        _source: IconTarget,
        _choice: &IconChoice,
    ) -> Option<Box<dyn Tray>> {
        None
    }
    /// Icebreak's tray icon at each of `sizes` pixels across, with the unread
    /// dot or without, as RGBA with its width and height: for a window that
    /// shows the tray itself.
    fn tray_icons(
        &self,
        _root: &Path,
        _source: IconTarget,
        _choice: &IconChoice,
        _unread: bool,
        _sizes: &[u32],
    ) -> Vec<(Vec<u8>, u32, u32)> {
        Vec::new()
    }
    /// Icebreak's icon as a PNG, which Windows shows on its notifications.
    fn notification_icon(&self) -> Option<&'static [u8]> {
        None
    }
    /// Notifications of this desktop's own, as `tray`: the window shows
    /// them through `rune-notify`.
    fn notifier(&self, _root: &Path, _tell: Tell) -> Option<Box<dyn Notifier>> {
        None
    }
    /// The window's icon where the window carries one (X11), as RGBA.
    fn window_icon(&self, _root: &Path, _choice: &IconChoice) -> Option<(Vec<u8>, u32, u32)> {
        None
    }
    /// The window's icon encoded as PNG bytes for toolkits like Rune (`set_app_icon`).
    fn window_icon_png(&self, root: &Path, choice: &IconChoice) -> Option<Vec<u8>> {
        let (rgba, width, height) = self.window_icon(root, choice)?;
        let img = image::RgbaImage::from_raw(width, height, rgba)?;
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .ok()?;
        Some(out)
    }
    fn supports_desktop_icons(&self) -> bool {
        false
    }
    /// Decodes and normalizes a chosen image off the window's thread.
    fn prepare_icon(&self, _path: &Path) -> Result<Vec<u8>, String> {
        Err("Custom icons are unavailable.".into())
    }
    /// Saves the prepared image in the data folder.
    fn save_icon(&self, _root: &Path, _target: IconTarget, _png: &[u8]) -> Result<(), String> {
        Err("Custom icons are unavailable.".into())
    }
    /// How long since anyone last pressed a key, moved the pointer or clicked
    /// anywhere on the computer, as Discord's client reads
    /// `powerMonitor.getSystemIdleTime`; none where this build can't tell,
    /// which leaves it to the window's own input. It may wait on D-Bus, so
    /// the window asks off its thread.
    fn system_idle(&self) -> Option<std::time::Duration> {
        None
    }
    /// Whether the microphone may be opened. A desktop doesn't ask; a phone
    /// does, once, before the first call.
    fn microphone_allowed(&self) -> bool {
        true
    }
    /// Shows the system's prompt for the microphone, which a call can't be
    /// joined without. The answer comes as [`Heard::Microphone`].
    fn ask_microphone(&self) {}
    /// What keeps a call going while the window doesn't run, where the
    /// system needs that: a phone's. It isn't a method of the window's
    /// thread like the rest, since that thread stops in the background.
    fn calls(&self) -> Option<Arc<dyn calls::Calls>> {
        None
    }
    /// What keeps Icebreak going while the window doesn't run: a phone's,
    /// none on a computer, whose window always does.
    fn background(&self) -> Option<Arc<dyn background::Background>> {
        None
    }
    /// Whether [`Desktop::show_page`] shows the pages Icebreak serves, which
    /// the window then doesn't say are in the browser.
    fn shows_pages(&self) -> bool {
        false
    }
    /// Shows `url` over the window if it's a page Icebreak serves itself, a
    /// captcha, and says whether it did; the browser opens it otherwise. A
    /// phone does: its browser would put Icebreak in the background, where the
    /// system stops it and nothing answers the page.
    fn show_page(&self, _url: &str) -> bool {
        false
    }
    /// The share sheet this platform has; menus offer Share where it has one.
    fn share_sheet(&self) -> ShareSheet {
        ShareSheet::Absent
    }
    /// Shows the share sheet, where [`Desktop::share_sheet`] is
    /// [`ShareSheet::Own`].
    fn share(&self, _sharing: Sharing) {}
    /// Whether there is a system photo picker and a camera app, which a
    /// phone's + offers.
    fn system_pictures(&self) -> bool {
        false
    }
    /// Shows the system's photo picker; [`Heard::Pictures`] answers.
    fn pick_photos(&self) {}
    /// Opens the system's camera app for one photo; [`Heard::Pictures`]
    /// answers.
    fn take_photo(&self) {}
    /// Gives back memory freed with the window.
    fn release_memory(&self) {}
    fn updates(&self) -> Option<&dyn Updates> {
        None
    }
    /// Watches keybinds (push to talk's key and the Keybinds page's) in
    /// every app it can, until what it returns is dropped. It tells
    /// `toggled` of a toggling one's press and `told` where they work each
    /// time that changes, both from the watcher's own threads.
    fn watch_keybinds(
        &self,
        _watched: Vec<Watched>,
        _runtime: &BackgroundRuntime,
        _toggled: Toggled,
        _told: Box<dyn Fn(Status) + Send + Sync>,
    ) -> Option<Box<dyn std::any::Any>> {
        None
    }
    /// Rests keybinds while one is recorded, and lets them work again.
    fn pause_keybinds(&self, _paused: bool) {}
    /// One of the window's own keys went down or up, by its scan code, or
    /// the window lost the focus (none), which lets the keys go: these run
    /// keybinds while nothing else hears the key, in other apps or here.
    fn window_key(&self, _scancode: Option<u32>, _pressed: bool) {}
}

/// Hears a toggling keybind's press, from any thread.
pub type Toggled = Arc<dyn Fn(Action) + Send + Sync>;

/// What a build without the root crate's modules has: nothing.
pub struct Nothing;

impl Desktop for Nothing {}
