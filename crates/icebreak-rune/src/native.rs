//! What only the native window can do for Icebreak, through the
//! [`rune::WindowHandle`] Rune hands over each time it makes the window
//! (`App::on_window`, in `lib.rs`):
//!
//! - **Flashing the taskbar button** on Windows (Settings → Notifications →
//!   "Flash the taskbar"), while a message arrives and Icebreak isn't in front;
//!   `FlashWindowEx` is Rune's, as `WindowHandle::flash`. It stops when the
//!   window gets the focus, as the iced window's did.
//! - **Blur behind the see-through window on X11** ([`x11_blur`]), which Rune
//!   doesn't draw ([`WindowBackdrop`] has Wayland's protocols and Windows'
//!   materials only).

use rune::{WindowBackdrop, WindowHandle};

use crate::window::Window;

#[cfg(target_os = "linux")]
mod x11_blur;

impl Window {
    /// Rune made the window, again after a Wayland close or a GPU release:
    /// keep its handle, and give a new X11 window the blur it should have.
    pub(crate) fn window_made(&mut self, window: WindowHandle) {
        self.around.window = Some(window);
        if matches!(self.around.backdrop.1, WindowBackdrop::Blur) {
            self.sync_x11_blur();
        }
    }

    /// Flashes the taskbar button for a message that arrived while Icebreak
    /// isn't in front, where the person asked for it.
    pub(crate) fn flash_taskbar(&self) {
        if cfg!(windows)
            && !self.around.focused
            && self.prefs.flag("flash_taskbar", true)
            && let Some(window) = &self.around.window
        {
            window.flash(true);
        }
    }

    /// The window has the focus: the flashing is answered.
    pub(crate) fn stop_flashing(&self) {
        if cfg!(windows)
            && let Some(window) = &self.around.window
        {
            window.flash(false);
        }
    }

    /// Puts KWin's blur property on the window, or takes it off, as the
    /// backdrop last asked says; nothing on any other window system.
    pub(crate) fn sync_x11_blur(&self) {
        #[cfg(target_os = "linux")]
        if let Some(window) = &self.around.window {
            let on = matches!(self.around.backdrop.1, WindowBackdrop::Blur);
            if x11_blur::ask(window, on) == Some(false) {
                tracing::debug!("the X11 window manager doesn't list blur behind windows");
            }
        }
    }
}
