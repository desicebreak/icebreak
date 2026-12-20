//! No starting at sign-in on Android and iOS, where apps don't start
//! themselves: Settings reads none, and hides the choice. `autostart.rs` is
//! the desktop's.

use icebreak_core::desktop::Autostart;

use icebreak_rune_kit::window::Window;

impl Window {
    pub(crate) fn read_autostart(&mut self) -> Option<Autostart> {
        None
    }

    pub(crate) fn change_autostart(&mut self, _mode: Autostart) {}

    pub(crate) fn refresh_autostart(&mut self) {}
}
