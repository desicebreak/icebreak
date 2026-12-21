//! The desktop's parts that the Rune window takes from the root crate
//! (`icebreak_protocol::desktop::Desktop`): the tray's icons' artwork, keybinds,
//! idle time on Linux and updates. The tray, notifications, the single
//! instance, starting at sign-in, Discord's links, the clipboard, files
//! dropped, the colour scheme and reduced motion are Rune's own.

use std::path::Path;

use icebreak_protocol::{
    desktop::{IconChoice, IconTarget, Tell},
    runtime::BackgroundRuntime,
};

use super::{Shell, release_memory};
use crate::{icon::Artwork, keybinds};

impl icebreak_protocol::desktop::Desktop for Shell {
    fn app_id(&self) -> &'static str {
        crate::APP_ID
    }

    fn start(&self, tell: Tell) {
        let _ = self.tell.set(tell);
    }

    fn tray_icons(
        &self,
        root: &Path,
        source: IconTarget,
        choice: &IconChoice,
        unread: bool,
        sizes: &[u32],
    ) -> Vec<(Vec<u8>, u32, u32)> {
        let artwork = Artwork::load(root, source, choice);
        sizes
            .iter()
            .filter_map(|&size| artwork.tray(size, unread))
            .map(|icon| (icon.pixels, icon.width, icon.height))
            .collect()
    }

    fn notification_icon(&self) -> Option<&'static [u8]> {
        #[cfg(windows)]
        {
            crate::icon::notification_png()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    #[cfg(target_os = "linux")]
    fn window_icon(&self, root: &Path, choice: &IconChoice) -> Option<(Vec<u8>, u32, u32)> {
        let icon = Artwork::load(root, IconTarget::Application, choice).window(64)?;
        Some((icon.pixels, icon.width, icon.height))
    }

    /// The window's icon on Windows, which Rune sets itself.
    #[cfg(windows)]
    fn window_icon_png(&self, root: &Path, choice: &IconChoice) -> Option<Vec<u8>> {
        crate::icon::window_png(&Artwork::load(root, IconTarget::Application, choice))
    }

    fn supports_desktop_icons(&self) -> bool {
        cfg!(any(windows, target_os = "linux"))
    }

    fn prepare_icon(&self, path: &Path) -> Result<Vec<u8>, String> {
        crate::icon::prepare(path)
    }

    fn save_icon(&self, root: &Path, target: IconTarget, png: &[u8]) -> Result<(), String> {
        crate::icon::save(root, target, png)
    }

    fn release_memory(&self) {
        release_memory();
    }

    fn system_idle(&self) -> Option<std::time::Duration> {
        crate::idle::time()
    }

    fn watch_keybinds(
        &self,
        watched: Vec<keybinds::Watched>,
        runtime: &BackgroundRuntime,
        toggled: icebreak_protocol::desktop::Toggled,
        told: Box<dyn Fn(keybinds::Status) + Send + Sync>,
    ) -> Option<Box<dyn std::any::Any>> {
        if watched.is_empty() {
            return None;
        }
        let watcher = keybinds::Watcher::start(watched, runtime, toggled, move |status| {
            tracing::info!(note = status.page_note(), "keybinds");
            told(status);
        });
        Some(Box::new(watcher))
    }

    fn pause_keybinds(&self, paused: bool) {
        keybinds::pause(paused);
    }

    fn window_key(&self, scancode: Option<u32>, pressed: bool) {
        keybinds::window_key(scancode, pressed);
    }

    fn updates(&self) -> Option<&dyn icebreak_protocol::desktop::Updates> {
        Some(self)
    }
}
